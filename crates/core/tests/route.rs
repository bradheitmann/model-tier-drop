use serde_json::{json, Value};
use tier_drop_core::route::{
    emitted_json, route, validate_route, validate_route_record, AssignedTier, Route, RouteDecision,
    RouteInputs, RouteOutcome, RouteRecord, Stage, Stage0Status, TierDropProof, Trigger,
    ROUTE_RECORD_SCHEMA_VERSION, ROUTE_SCHEMA_VERSION,
};
use tier_drop_core::{
    plan_next, record_sha256, Attempt, Candidate, Disqualification, DisqualificationReason, Plan,
    Policy, Registry, SkipReason, Task, Tier, DISQUALIFICATION_SCHEMA_VERSION,
};

const PROMPT_KEYS: [&str; 7] = [
    "schema_version",
    "stage",
    "assigned_tier",
    "requires_approval",
    "tier_drop_proof",
    "handoff_context",
    "triggers",
];

const PROOF_KEYS: [&str; 2] = ["system_1_exclusion", "specialized_slm_exclusion"];

const STAGE_STRINGS: [(Stage, &str); 4] = [
    (Stage::TierDropGate, "tier_drop_gate"),
    (Stage::PreDispatchExtreme, "pre_dispatch_extreme"),
    (Stage::DispatchToOutrider, "dispatch_to_outrider"),
    (Stage::PostOutriderRoute, "post_outrider_route"),
];

const TIER_STRINGS: [(AssignedTier, &str); 7] = [
    (AssignedTier::System1, "system-1"),
    (AssignedTier::SpecializedSlm, "specialized-slm"),
    (AssignedTier::Flash, "flash"),
    (AssignedTier::Core, "core"),
    (AssignedTier::Frontier, "frontier"),
    (AssignedTier::FrontierElite, "frontier-elite"),
    (AssignedTier::OutriderScout, "outrider-scout"),
];

const LLM_TIERS: [AssignedTier; 5] = [
    AssignedTier::Flash,
    AssignedTier::Core,
    AssignedTier::Frontier,
    AssignedTier::FrontierElite,
    AssignedTier::OutriderScout,
];

const ALLOWED_PAIRS: [(Stage, AssignedTier); 10] = [
    (Stage::TierDropGate, AssignedTier::System1),
    (Stage::TierDropGate, AssignedTier::SpecializedSlm),
    (Stage::DispatchToOutrider, AssignedTier::OutriderScout),
    (Stage::PreDispatchExtreme, AssignedTier::Flash),
    (Stage::PreDispatchExtreme, AssignedTier::Frontier),
    (Stage::PreDispatchExtreme, AssignedTier::FrontierElite),
    (Stage::PostOutriderRoute, AssignedTier::Flash),
    (Stage::PostOutriderRoute, AssignedTier::Core),
    (Stage::PostOutriderRoute, AssignedTier::Frontier),
    (Stage::PostOutriderRoute, AssignedTier::FrontierElite),
];

const SHAPE_MISMATCH_GENERATE: &str = "system_one: shape_mismatch: task shape `generate` is not a decision shape (classify, choose, route, yes_no)";

fn task(task_id: &str, family: &str, shape: &str) -> Task {
    serde_json::from_value(json!({
        "schema_version": "tier-drop.task/1",
        "task_id": task_id,
        "family": family,
        "shape": shape,
        "input_sha256": "0".repeat(64),
        "rights": { "process": true, "train": true, "send_remote": true, "export": true },
        "floors": [
            { "metric": "quality", "min": 0.9 },
            { "metric": "accuracy", "min": 0.9 },
            { "metric": "completeness", "min": 0.9 }
        ],
        "qos": { "availability_min": 0.99, "p95_latency_max_ms": 8000, "error_rate_max": 0.02 },
        "review": "strict",
        "metadata": {},
        "created_at": "2026-10-19T10:00:00Z"
    }))
    .unwrap()
}

fn task_classify() -> Task {
    task("t-classify", "ticket.priority", "classify")
}

fn task_generate() -> Task {
    task("t-generate", "release_notes.draft", "generate")
}

fn task_invoice() -> Task {
    task("t-invoice", "invoice.total_extract", "extract")
}

fn example_tasks() -> Vec<Task> {
    vec![task_classify(), task_generate(), task_invoice()]
}

fn policy_tailored_last() -> Policy {
    Policy {
        tailored_first: false,
        ..Policy::default()
    }
}

fn dq(family: &str, tier: Tier, id: &str) -> Disqualification {
    Disqualification {
        schema_version: DISQUALIFICATION_SCHEMA_VERSION.to_string(),
        disqualification_id: id.into(),
        family: family.into(),
        tier,
        reason: DisqualificationReason::Operator,
        evidence: vec!["a-evidence".into()],
        detail: "test".into(),
        registry_as_of: "2026-10-19".into(),
        decided_at: "2026-10-19T09:00:00Z".into(),
        expires_at: None,
        held_out: None,
        record_sha256: String::new(),
    }
}

fn failed_attempt(task: &Task, id: &str, candidate: &Candidate, tier: Tier) -> Attempt {
    serde_json::from_value(json!({
        "schema_version": "tier-drop.attempt/2",
        "attempt_id": id,
        "task_id": task.task_id,
        "family": task.family,
        "tier": tier,
        "candidate": candidate,
        "outcome": "failed",
        "metrics": {},
        "judge": { "kind": "deterministic", "ref": "exact-match" },
        "cost_micro_usd": 1000,
        "latency_ms": 500,
        "tokens": { "input": 100, "output": 20 },
        "input_sha256": task.input_sha256,
        "output_sha256": null,
        "rights": { "process": true, "train": true, "send_remote": true, "export": true },
        "eval_item_id": null,
        "recorded_at": "2026-10-19T11:00:00Z"
    }))
    .unwrap()
}

fn routed(outcome: RouteOutcome) -> RouteDecision {
    match outcome {
        RouteOutcome::Routed(d) => *d,
        RouteOutcome::Refused { issues, skipped } => {
            panic!("expected a route, got refused: {issues:?} {skipped:?}")
        }
    }
}

fn route_of(
    task: &Task,
    dqs: &[Disqualification],
    attempts: &[Attempt],
    policy: &Policy,
) -> RouteDecision {
    routed(route(
        task,
        &Registry::example(),
        dqs,
        attempts,
        policy,
        now(),
    ))
}

fn proof(s1: Option<&str>, slm: Option<&str>) -> TierDropProof {
    TierDropProof {
        system_1_exclusion: s1.map(str::to_string),
        specialized_slm_exclusion: slm.map(str::to_string),
    }
}

fn valid_proof_for(tier: AssignedTier) -> TierDropProof {
    match tier {
        AssignedTier::System1 => proof(None, None),
        AssignedTier::SpecializedSlm => proof(Some("system_one: shape_mismatch: x"), None),
        _ => proof(
            Some("system_one: shape_mismatch: x"),
            Some("specialised: no_provisioned_candidates: y"),
        ),
    }
}

fn a_route(stage: Stage, tier: AssignedTier, tier_drop_proof: TierDropProof) -> Route {
    Route {
        schema_version: ROUTE_SCHEMA_VERSION.to_string(),
        stage,
        assigned_tier: tier,
        requires_approval: false,
        tier_drop_proof,
        handoff_context: None,
        triggers: vec!["pre_llm_tiers_excluded".into()],
    }
}

fn stage_for(tier: AssignedTier) -> Stage {
    ALLOWED_PAIRS
        .iter()
        .find(|(_, t)| *t == tier)
        .map(|(s, _)| *s)
        .unwrap()
}

fn codes(issues: &[tier_drop_core::Issue]) -> Vec<String> {
    issues.iter().map(|i| i.code.clone()).collect()
}

fn record_for(
    task: &Task,
    dqs: &[Disqualification],
    attempts: &[Attempt],
    policy: &Policy,
) -> RouteRecord {
    let registry = Registry::example();
    let decision = routed(route(task, &registry, dqs, attempts, policy, now()));
    let inputs = RouteInputs::of(task, &registry, policy, dqs, attempts);
    RouteRecord::new(task, &decision, inputs, "2026-12-16T12:00:00Z")
}

fn key_positions(text: &str, keys: &[&str]) -> Vec<usize> {
    keys.iter()
        .map(|k| {
            text.find(&format!("\"{k}\":"))
                .unwrap_or_else(|| panic!("key {k} missing from {text}"))
        })
        .collect()
}

#[test]
fn route_object_keys_and_order_match_the_prompt() {
    let d = route_of(&task_generate(), &[], &[], &Policy::default());
    let printed = emitted_json(&d.route);
    let positions = key_positions(&printed, &PROMPT_KEYS);
    assert!(positions.windows(2).all(|w| w[0] < w[1]), "{printed}");
    let proof_positions = key_positions(&printed, &PROOF_KEYS);
    assert!(proof_positions[0] < proof_positions[1]);
    assert!(positions[4] < proof_positions[0] && proof_positions[1] < positions[5]);
    let v: Value = serde_json::from_str(&printed).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut expected = PROMPT_KEYS.to_vec();
    expected.sort_unstable();
    assert_eq!(keys, expected);
    let mut pkeys: Vec<&str> = v["tier_drop_proof"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    pkeys.sort_unstable();
    assert_eq!(
        pkeys,
        vec!["specialized_slm_exclusion", "system_1_exclusion"]
    );
    assert_eq!(v["schema_version"], "tier-drop.route/1");
}

#[test]
fn route_vocabulary_strings_match_the_prompt() {
    for (stage, s) in STAGE_STRINGS {
        assert_eq!(serde_json::to_value(stage).unwrap(), json!(s));
        assert_eq!(stage.as_str(), s);
        assert_eq!(serde_json::from_value::<Stage>(json!(s)).unwrap(), stage);
    }
    for (tier, s) in TIER_STRINGS {
        assert_eq!(serde_json::to_value(tier).unwrap(), json!(s));
        assert_eq!(tier.as_str(), s);
        assert_eq!(
            serde_json::from_value::<AssignedTier>(json!(s)).unwrap(),
            tier
        );
    }
    assert_eq!(Stage::ALL.len(), STAGE_STRINGS.len());
    assert_eq!(AssignedTier::ALL.len(), TIER_STRINGS.len());
    for t in example_tasks() {
        for p in [Policy::default(), policy_tailored_last()] {
            let printed = emitted_json(&route_of(&t, &[], &[], &p).route);
            assert!(printed.is_ascii(), "{printed}");
        }
    }
    let curly = task("t-curly", "ticket\u{201c}priority\u{201d}", "generate");
    let printed = emitted_json(&route_of(&curly, &[], &[], &Policy::default()).route);
    assert!(printed.is_ascii(), "{printed}");
    assert!(!printed.contains('\u{201c}'));
    let back: Route = serde_json::from_str(&printed).unwrap();
    assert!(back
        .tier_drop_proof
        .specialized_slm_exclusion
        .unwrap()
        .contains("ticket\u{201c}priority\u{201d}"));
}

#[test]
fn route_llm_tier_without_both_proofs_is_refused() {
    let good_s1 = Some("system_one: shape_mismatch: x");
    let good_slm = Some("specialised: no_provisioned_candidates: y");
    for tier in LLM_TIERS {
        let stage = stage_for(tier);
        assert!(tier.is_llm(), "{tier:?}");
        assert!(validate_route(&a_route(stage, tier, proof(good_s1, good_slm))).is_empty());
        let cases: [(TierDropProof, &[&str]); 5] = [
            (proof(None, good_slm), &["system_1_exclusion"]),
            (proof(good_s1, None), &["specialized_slm_exclusion"]),
            (
                proof(None, None),
                &["system_1_exclusion", "specialized_slm_exclusion"],
            ),
            (proof(Some(""), good_slm), &["system_1_exclusion"]),
            (proof(good_s1, Some("")), &["specialized_slm_exclusion"]),
        ];
        for (p, missing) in cases {
            let issues = validate_route(&a_route(stage, tier, p.clone()));
            let missing_issues: Vec<_> = issues
                .iter()
                .filter(|i| i.code == "tier_drop_proof_missing")
                .collect();
            assert_eq!(
                missing_issues.len(),
                missing.len(),
                "{tier:?} {p:?}: {issues:?}"
            );
            for field in missing {
                assert!(
                    missing_issues.iter().any(|i| i.message.contains(field)),
                    "{tier:?} {p:?} does not name {field}: {issues:?}"
                );
            }
            assert_eq!(issues.len(), missing.len(), "{tier:?} {p:?}: {issues:?}");
        }
    }
    assert!(!AssignedTier::System1.is_llm());
    assert!(!AssignedTier::SpecializedSlm.is_llm());
}

#[test]
fn route_pre_llm_tier_with_unexpected_proof_is_refused() {
    let s1 = Some("system_one: shape_mismatch: x");
    let slm = Some("specialised: no_provisioned_candidates: y");
    let gate = Stage::TierDropGate;
    let sys1 = AssignedTier::System1;
    let spec = AssignedTier::SpecializedSlm;
    assert!(validate_route(&a_route(gate, sys1, proof(None, None))).is_empty());
    for p in [proof(s1, None), proof(None, slm), proof(s1, slm)] {
        assert_eq!(
            codes(&validate_route(&a_route(gate, sys1, p))),
            vec!["tier_drop_proof_unexpected"]
        );
    }
    assert!(validate_route(&a_route(gate, spec, proof(None, None))).is_empty());
    assert!(validate_route(&a_route(gate, spec, proof(s1, None))).is_empty());
    for p in [proof(None, slm), proof(s1, slm)] {
        let issues = validate_route(&a_route(gate, spec, p));
        assert_eq!(codes(&issues), vec!["tier_drop_proof_unexpected"]);
        assert!(issues[0].message.contains("specialized_slm_exclusion"));
    }
}

#[test]
fn route_stage_tier_mismatch_is_refused() {
    let mut disallowed = 0;
    for (stage, _) in STAGE_STRINGS {
        for (tier, _) in TIER_STRINGS {
            let issues = validate_route(&a_route(stage, tier, valid_proof_for(tier)));
            if ALLOWED_PAIRS.contains(&(stage, tier)) {
                assert!(issues.is_empty(), "{stage:?} {tier:?}: {issues:?}");
            } else {
                disallowed += 1;
                assert_eq!(
                    codes(&issues),
                    vec!["stage_tier_mismatch"],
                    "{stage:?} {tier:?}"
                );
            }
        }
    }
    assert_eq!(disallowed, 18);
    let moved_up = |triggers: &[&str]| {
        let mut r = a_route(
            Stage::PreDispatchExtreme,
            AssignedTier::Core,
            valid_proof_for(AssignedTier::Core),
        );
        r.triggers = triggers.iter().map(|t| t.to_string()).collect();
        validate_route(&r)
    };
    assert!(moved_up(&[
        "pre_llm_tiers_excluded",
        "single_named_file",
        "zero_fan_out",
        "exact_change_specified",
        "assigned_tier_empty_moved_up: flash"
    ])
    .is_empty());
    for triggers in [
        &["pre_llm_tiers_excluded"][..],
        &[
            "pre_llm_tiers_excluded",
            "assigned_tier_empty_moved_up: core",
        ],
        &["pre_llm_tiers_excluded", "assigned_tier_empty_moved_up"],
    ] {
        let issues = moved_up(triggers);
        assert_eq!(codes(&issues), vec!["stage_tier_mismatch"], "{triggers:?}");
        assert!(
            issues[0]
                .message
                .contains("only with the trigger `assigned_tier_empty_moved_up: flash`"),
            "{issues:?}"
        );
    }
    for (stage, _) in STAGE_STRINGS {
        for (tier, _) in TIER_STRINGS {
            if ALLOWED_PAIRS.contains(&(stage, tier))
                || (stage, tier) == (Stage::PreDispatchExtreme, AssignedTier::Core)
            {
                continue;
            }
            let mut r = a_route(stage, tier, valid_proof_for(tier));
            r.triggers
                .push("assigned_tier_empty_moved_up: flash".into());
            assert_eq!(
                codes(&validate_route(&r)),
                vec!["stage_tier_mismatch"],
                "{stage:?} {tier:?}"
            );
        }
    }
}

#[test]
fn route_requires_approval_outside_frontier_elite_is_refused() {
    for (tier, _) in TIER_STRINGS {
        let mut r = a_route(stage_for(tier), tier, valid_proof_for(tier));
        r.requires_approval = true;
        let issues = codes(&validate_route(&r));
        if tier == AssignedTier::FrontierElite {
            assert!(issues.is_empty(), "{issues:?}");
        } else {
            assert_eq!(
                issues,
                vec!["requires_approval_outside_frontier_elite"],
                "{tier:?}"
            );
        }
    }
}

#[test]
fn route_handoff_context_outside_post_outrider_is_refused() {
    for (stage, tier) in ALLOWED_PAIRS {
        let mut r = a_route(stage, tier, valid_proof_for(tier));
        r.handoff_context = Some("src/lib.rs:10-20; cargo test x".into());
        let issues = codes(&validate_route(&r));
        if stage == Stage::PostOutriderRoute {
            assert!(issues.is_empty(), "{issues:?}");
        } else {
            assert_eq!(
                issues,
                vec!["handoff_context_outside_post_outrider"],
                "{stage:?}"
            );
        }
    }
}

#[test]
fn route_schema_version_other_than_v1_is_refused() {
    let mut r = a_route(
        Stage::TierDropGate,
        AssignedTier::System1,
        proof(None, None),
    );
    r.schema_version = "tier-drop.route/2".into();
    let issues = validate_route(&r);
    assert_eq!(codes(&issues), vec!["route_schema_version_unsupported"]);
    assert!(issues[0].message.contains("tier-drop.route/2"));
    assert!(issues[0].message.contains("tier-drop.route/1"));
}

#[test]
fn stage0_decision_task_routes_system_1() {
    let d = route_of(&task_classify(), &[], &[], &Policy::default());
    assert_eq!(d.route.stage, Stage::TierDropGate);
    assert_eq!(d.route.assigned_tier, AssignedTier::System1);
    assert_eq!(d.route.tier_drop_proof, proof(None, None));
    assert_eq!(d.engine_tier, Some(Tier::SystemOne));
    assert_eq!(
        d.candidates,
        vec![
            Candidate::single("jev", "none"),
            Candidate::single("laya", "none")
        ]
    );
    let plan = plan_next(
        &task_classify(),
        &Registry::example(),
        &[],
        &[],
        &Policy::default(),
        now(),
    );
    match plan {
        Plan::Try { candidates, .. } => assert_eq!(candidates, d.candidates),
        other => panic!("{other:?}"),
    }
    assert_eq!(d.triggers, vec![Trigger::System1Open]);
    assert_eq!(d.route.triggers, vec!["system_1_open"]);
    assert_eq!(d.stage0.len(), 1);
    assert_eq!(d.stage0[0].tier, Tier::SystemOne);
    assert_eq!(d.stage0[0].status, Stage0Status::Open);
}

#[test]
fn stage0_awaiting_disqualification_holds_system_1() {
    let t = task_classify();
    let attempts: Vec<Attempt> = ["jev", "laya"]
        .iter()
        .enumerate()
        .map(|(i, m)| {
            failed_attempt(
                &t,
                &format!("a{i}"),
                &Candidate::single(m, "none"),
                Tier::SystemOne,
            )
        })
        .collect();
    let d = route_of(&t, &[], &attempts, &Policy::default());
    assert_eq!(d.route.stage, Stage::TierDropGate);
    assert_eq!(d.route.assigned_tier, AssignedTier::System1);
    assert!(d.candidates.is_empty());
    assert_eq!(d.triggers, vec![Trigger::System1AwaitsDisqualification]);
    assert_eq!(d.route.triggers, vec!["system_1_awaits_disqualification"]);
    assert_eq!(d.stage0[0].status, Stage0Status::AwaitingDisqualification);
    assert_eq!(d.route.tier_drop_proof, proof(None, None));
}

#[test]
fn stage0_generate_task_passes_with_both_proofs() {
    let d = route_of(&task_generate(), &[], &[], &Policy::default());
    assert_eq!(d.route.stage, Stage::DispatchToOutrider);
    assert_eq!(d.route.assigned_tier, AssignedTier::OutriderScout);
    assert_eq!(d.engine_tier, None);
    assert!(d.candidates.is_empty());
    assert_eq!(
        d.route.tier_drop_proof.system_1_exclusion.as_deref(),
        Some(SHAPE_MISMATCH_GENERATE)
    );
    let slm = d.route.tier_drop_proof.specialized_slm_exclusion.unwrap();
    assert!(
        slm.contains("specialised: no_provisioned_candidates: "),
        "{slm}"
    );
    assert!(
        slm.contains("tailored: no_provisioned_candidates: "),
        "{slm}"
    );
    assert_eq!(slm.split("; ").count(), 2);
    assert_eq!(
        d.triggers,
        vec![Trigger::PreLlmTiersExcluded, Trigger::NoStage1Inputs]
    );
    assert_eq!(d.route.handoff_context, None);
    assert!(!d.route.requires_approval);
    let tiers: Vec<Tier> = d.stage0.iter().map(|e| e.tier).collect();
    assert_eq!(
        tiers,
        vec![Tier::SystemOne, Tier::Specialised, Tier::Tailored]
    );
    assert!(d
        .stage0
        .iter()
        .all(|e| e.status == Stage0Status::Excluded && e.reason.is_some()));
    assert_eq!(d.stage0[0].reason, Some(SkipReason::ShapeMismatch));
}

#[test]
fn stage0_disqualified_system_1_is_named_in_the_proof() {
    let t = task_classify();
    let dqs = vec![dq(&t.family, Tier::SystemOne, "dq-0123456789abcdef")];
    let d = route_of(&t, &dqs, &[], &Policy::default());
    assert_eq!(d.route.assigned_tier, AssignedTier::OutriderScout);
    assert_eq!(d.route.stage, Stage::DispatchToOutrider);
    let s1 = d.route.tier_drop_proof.system_1_exclusion.unwrap();
    assert!(s1.contains("system_one: disqualified:"), "{s1}");
    assert!(s1.contains("dq-0123456789abcdef"), "{s1}");
    assert!(d.route.tier_drop_proof.specialized_slm_exclusion.is_some());
}

#[test]
fn stage0_invoice_task_takes_tailored_first() {
    let d = route_of(&task_invoice(), &[], &[], &Policy::default());
    assert_eq!(d.route.stage, Stage::TierDropGate);
    assert_eq!(d.route.assigned_tier, AssignedTier::SpecializedSlm);
    assert_eq!(d.engine_tier, Some(Tier::Tailored));
    assert_eq!(d.route.tier_drop_proof, proof(None, None));
    assert_eq!(
        d.candidates,
        vec![Candidate::single("invoice-total-tailored", "none")]
    );
    assert_eq!(d.triggers, vec![Trigger::SpecializedSlmOpen]);
    assert_eq!(d.stage0.len(), 1);
    assert_eq!(d.stage0[0].tier, Tier::Tailored);
}

#[test]
fn stage0_specialised_after_system_1_carries_its_exclusion() {
    let d = route_of(&task_invoice(), &[], &[], &policy_tailored_last());
    assert_eq!(d.route.assigned_tier, AssignedTier::SpecializedSlm);
    assert_eq!(d.engine_tier, Some(Tier::Specialised));
    assert_eq!(d.candidates[0], Candidate::single("docling", "none"));
    let s1 = d.route.tier_drop_proof.system_1_exclusion.clone().unwrap();
    assert!(s1.starts_with("system_one: shape_mismatch:"), "{s1}");
    assert_eq!(d.route.tier_drop_proof.specialized_slm_exclusion, None);
    let tiers: Vec<Tier> = d.stage0.iter().map(|e| e.tier).collect();
    assert_eq!(tiers, vec![Tier::SystemOne, Tier::Specialised]);
}

#[test]
fn stage0_tailored_last_still_blocks_llm_tiers() {
    let t = task_invoice();
    let p = policy_tailored_last();
    let dqs = vec![dq(&t.family, Tier::Specialised, "dq-specialised00000")];
    let plan = plan_next(&t, &Registry::example(), &dqs, &[], &p, now());
    match plan {
        Plan::Try { tier, .. } => assert_eq!(tier, Tier::CheapGeneralist),
        other => panic!("{other:?}"),
    }
    let d = route_of(&t, &dqs, &[], &p);
    assert_eq!(d.route.stage, Stage::TierDropGate);
    assert_eq!(d.route.assigned_tier, AssignedTier::SpecializedSlm);
    assert_eq!(d.engine_tier, Some(Tier::Tailored));
    assert_eq!(
        d.candidates,
        vec![Candidate::single("invoice-total-tailored", "none")]
    );
    let s1 = d.route.tier_drop_proof.system_1_exclusion.clone().unwrap();
    assert!(s1.starts_with("system_one: shape_mismatch:"), "{s1}");
    let tiers: Vec<Tier> = d.stage0.iter().map(|e| e.tier).collect();
    assert_eq!(
        tiers,
        vec![Tier::SystemOne, Tier::Specialised, Tier::Tailored]
    );
}

#[test]
fn route_record_specialized_slm_without_system_1_exclusion_is_refused() {
    let mut rec = record_for(&task_invoice(), &[], &[], &policy_tailored_last());
    assert!(validate_route_record(&rec).is_empty());
    rec.route.tier_drop_proof.system_1_exclusion = None;
    assert!(validate_route(&rec.route).is_empty());
    assert_eq!(
        codes(&validate_route_record(&rec)),
        vec!["system_1_exclusion_missing"]
    );
    rec.route.tier_drop_proof.system_1_exclusion = Some(String::new());
    assert!(codes(&validate_route_record(&rec)).contains(&"system_1_exclusion_missing".to_string()));
    let first = record_for(&task_invoice(), &[], &[], &Policy::default());
    assert_eq!(first.route.tier_drop_proof.system_1_exclusion, None);
    assert!(validate_route_record(&first).is_empty());
}

#[test]
fn stage0_ladder_exhausted_gives_no_route() {
    let t = task_classify();
    let dqs: Vec<Disqualification> = Tier::ladder_default()
        .into_iter()
        .map(|tier| dq(&t.family, tier, &format!("dq-{}", tier.as_str())))
        .collect();
    match route(
        &t,
        &Registry::example(),
        &dqs,
        &[],
        &Policy::default(),
        now(),
    ) {
        RouteOutcome::Refused { issues, skipped } => {
            assert_eq!(codes(&issues), vec!["ladder_exhausted"]);
            let reasons: Vec<(Tier, SkipReason)> =
                skipped.iter().map(|s| (s.tier, s.reason)).collect();
            assert_eq!(
                reasons,
                vec![
                    (Tier::SystemOne, SkipReason::Disqualified),
                    (Tier::Specialised, SkipReason::NoProvisionedCandidates),
                    (Tier::CheapGeneralist, SkipReason::Disqualified),
                    (Tier::Frontier, SkipReason::Disqualified),
                    (Tier::Tailored, SkipReason::NoProvisionedCandidates),
                ]
            );
        }
        RouteOutcome::Routed(d) => panic!("expected no route, got {:?}", d.route),
    }
}

fn every_disqualification_subset(t: &Task) -> Vec<Vec<Disqualification>> {
    (0u32..32)
        .map(|mask| {
            Tier::ALL
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, tier)| dq(&t.family, *tier, &format!("dq-{}-{mask}", tier.as_str())))
                .collect()
        })
        .collect()
}

fn every_routed_record() -> Vec<RouteRecord> {
    let registry = Registry::example();
    let mut out = Vec::new();
    for t in example_tasks() {
        for p in [Policy::default(), policy_tailored_last()] {
            for dqs in every_disqualification_subset(&t) {
                if let RouteOutcome::Routed(d) = route(&t, &registry, &dqs, &[], &p, now()) {
                    let inputs = RouteInputs::of(&t, &registry, &p, &dqs, &[]);
                    out.push(RouteRecord::new(&t, &d, inputs, "2026-12-16T12:00:00Z"));
                }
            }
        }
    }
    out
}

#[test]
fn route_never_emits_an_llm_tier_without_proofs() {
    let records = every_routed_record();
    assert!(records.len() > 100, "{}", records.len());
    let mut llm = 0;
    for rec in &records {
        let p = &rec.route.tier_drop_proof;
        if rec.route.assigned_tier.is_llm() {
            llm += 1;
            assert!(
                p.system_1_exclusion
                    .as_deref()
                    .is_some_and(|s| !s.is_empty()),
                "{rec:?}"
            );
            assert!(
                p.specialized_slm_exclusion
                    .as_deref()
                    .is_some_and(|s| !s.is_empty()),
                "{rec:?}"
            );
        }
        assert!(validate_route(&rec.route).is_empty(), "{rec:?}");
        assert!(validate_route_record(rec).is_empty(), "{rec:?}");
    }
    assert!(llm > 0);
}

#[test]
fn flash_is_never_assigned_without_both_pre_llm_proofs() {
    let s1 = Some("system_one: shape_mismatch: x");
    let slm = Some("specialised: no_provisioned_candidates: y");
    for stage in [Stage::PreDispatchExtreme, Stage::PostOutriderRoute] {
        let ok = a_route(stage, AssignedTier::Flash, proof(s1, slm));
        assert!(validate_route(&ok).is_empty());
        for (p, field) in [
            (proof(s1, None), "specialized_slm_exclusion"),
            (proof(s1, Some("")), "specialized_slm_exclusion"),
            (proof(None, slm), "system_1_exclusion"),
            (proof(Some(""), slm), "system_1_exclusion"),
        ] {
            let issues = validate_route(&a_route(stage, AssignedTier::Flash, p.clone()));
            assert_eq!(
                codes(&issues),
                vec!["tier_drop_proof_missing"],
                "{stage:?} {p:?}"
            );
            assert!(issues[0].message.contains(field), "{issues:?}");
        }
    }
    for rec in every_routed_record() {
        if rec.route.assigned_tier == AssignedTier::Flash {
            let p = &rec.route.tier_drop_proof;
            assert!(p
                .system_1_exclusion
                .as_deref()
                .is_some_and(|s| !s.is_empty()));
            assert!(p
                .specialized_slm_exclusion
                .as_deref()
                .is_some_and(|s| !s.is_empty()));
        }
    }
    let mut rec = record_for(&task_generate(), &[], &[], &Policy::default());
    rec.route.stage = Stage::PostOutriderRoute;
    rec.route.assigned_tier = AssignedTier::Flash;
    assert!(validate_route_record(&rec).is_empty());
    rec.route.tier_drop_proof.specialized_slm_exclusion = None;
    assert_eq!(
        codes(&validate_route_record(&rec)),
        vec!["tier_drop_proof_missing"]
    );
}

#[test]
fn route_inputs_digest_changes_with_each_input() {
    let registry = Registry::example();
    let policy = Policy::default();
    let t = task_generate();
    let base = RouteInputs::of(&t, &registry, &policy, &[], &[]);
    let base_digest = base.sha256();
    let mut changed_task = t.clone();
    changed_task.floors[0].min = 0.8;
    let mut changed_registry = registry.clone();
    changed_registry.models[0].notes.push('.');
    let changed_policy = policy_tailored_last();
    let one_dq = vec![dq(&t.family, Tier::Frontier, "dq-aaaaaaaaaaaaaaaa")];
    let one_attempt = vec![failed_attempt(
        &t,
        "a-one",
        &Candidate::single("glm-5.3-flash", "none"),
        Tier::CheapGeneralist,
    )];
    let variants = [
        RouteInputs::of(&changed_task, &registry, &policy, &[], &[]),
        RouteInputs::of(&t, &changed_registry, &policy, &[], &[]),
        RouteInputs::of(&t, &registry, &changed_policy, &[], &[]),
        RouteInputs::of(&t, &registry, &policy, &one_dq, &[]),
        RouteInputs::of(&t, &registry, &policy, &[], &one_attempt),
    ];
    let mut digests = vec![base_digest.clone()];
    for v in &variants {
        let d = v.sha256();
        assert_ne!(d, base_digest, "{v:?}");
        assert!(!digests.contains(&d));
        digests.push(d);
    }
    assert_eq!(
        variants[3].disqualification_ids,
        vec!["dq-aaaaaaaaaaaaaaaa"]
    );
    assert_eq!(variants[4].attempt_ids, vec!["a-one"]);
    let decision = route_of(&t, &[], &[], &policy);
    let rec = RouteRecord::new(&t, &decision, base, "2026-12-16T12:00:00Z");
    assert_eq!(rec.inputs_sha256, base_digest);
    assert_eq!(rec.route_id, format!("rt-{}", &base_digest[..16]));
    assert_eq!(rec.schema_version, ROUTE_RECORD_SCHEMA_VERSION);
    assert_eq!(rec.schema_version, "tier-drop.route_record/1");
    let value = serde_json::to_value(&rec).unwrap();
    assert_eq!(rec.record_sha256, record_sha256(&value));
    assert_eq!(
        rec.inputs_sha256,
        tier_drop_core::sha256_hex(tier_drop_core::canonical_json(&value["inputs"]).as_bytes())
    );
    let b_then_a = [
        dq(&t.family, Tier::Frontier, "dq-b"),
        dq(&t.family, Tier::Frontier, "dq-a"),
    ];
    let a_then_b = [b_then_a[1].clone(), b_then_a[0].clone()];
    let sorted = RouteInputs::of(&t, &registry, &policy, &b_then_a, &[]);
    assert_eq!(sorted.disqualification_ids, vec!["dq-a", "dq-b"]);
    assert_eq!(
        sorted.sha256(),
        RouteInputs::of(&t, &registry, &policy, &a_then_b, &[]).sha256()
    );
}

#[test]
fn emitted_triggers_are_rendered_from_typed_triggers() {
    for rec in every_routed_record() {
        let rendered: Vec<String> = rec.triggers.iter().map(|t| t.render()).collect();
        assert_eq!(rendered, rec.route.triggers);
        assert!(!rec.triggers.is_empty());
    }
    let all = [
        (Trigger::System1Open, "system_1_open"),
        (
            Trigger::System1AwaitsDisqualification,
            "system_1_awaits_disqualification",
        ),
        (Trigger::SpecializedSlmOpen, "specialized_slm_open"),
        (
            Trigger::SpecializedSlmAwaitsDisqualification,
            "specialized_slm_awaits_disqualification",
        ),
        (Trigger::PreLlmTiersExcluded, "pre_llm_tiers_excluded"),
        (Trigger::NoStage1Inputs, "no_stage_1_inputs"),
    ];
    for (t, s) in all {
        assert_eq!(t.render(), s);
        assert_eq!(serde_json::to_value(t).unwrap(), json!(s));
    }
}

#[test]
fn route_record_holds_the_normative_fields_and_no_task_text() {
    let rec = record_for(&task_classify(), &[], &[], &Policy::default());
    let v = serde_json::to_value(&rec).unwrap();
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "candidates",
            "decided_at",
            "engine_tier",
            "family",
            "inputs",
            "inputs_sha256",
            "record_sha256",
            "route",
            "route_id",
            "schema_version",
            "stage0",
            "task_id",
            "triggers"
        ]
    );
    let mut input_keys: Vec<&str> = v["inputs"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    input_keys.sort_unstable();
    assert_eq!(
        input_keys,
        vec![
            "attempt_ids",
            "disqualification_ids",
            "policy_sha256",
            "registry_sha256",
            "task_sha256"
        ]
    );
    assert_eq!(
        v["stage0"][0],
        json!({"tier": "system_one", "status": "open", "reason": null, "detail": ""})
    );
    assert_eq!(v["engine_tier"], "system_one");
    assert_eq!(v["decided_at"], "2026-12-16T12:00:00Z");
    assert!(!v.to_string().contains("input_sha256"));
    let back: RouteRecord = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(back, rec);
    let mut newer = v;
    newer["schema_version"] = json!("tier-drop.route_record/2");
    let err = serde_json::from_value::<RouteRecord>(newer)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("tier-drop.route_record/2") && err.contains("tier-drop.route_record/1"),
        "{err}"
    );
}

fn now() -> tier_drop_core::UtcInstant {
    tier_drop_core::UtcInstant::parse("2026-12-16T12:00:00Z").expect("a fixed UTC instant")
}
