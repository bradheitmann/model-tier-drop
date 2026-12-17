use serde_json::{json, Value};
use tier_drop_core::policy::{
    POLICY_V1, POLICY_V2, POLICY_V3, POLICY_V4, POLICY_V5, PROBE_CORE_NEAR_ZERO_BP_GUESS,
};
use tier_drop_core::route::{
    route, route_with_evidence, route_with_inputs, validate_route, validate_route_record,
    AssignedTier, BasisPoints, PreDispatchInputs, RouteDecision, RouteEvidence, RouteInputs,
    RouteOutcome, RouteRecord, Stage, TaskTag, Trigger, ROUTE_INPUTS_V1, ROUTE_RECORD_V1,
    ROUTE_RECORD_V2, ROUTE_RECORD_V3, ROUTE_RECORD_V4,
};
use tier_drop_core::{
    plan_next, Attempt, Candidate, Disqualification, DisqualificationReason, ExecutionTier, Plan,
    Policy, Registry, RouteFacts, Task, Tier, UtcInstant, DISQUALIFICATION_SCHEMA_VERSION,
};

const REGISTRY_V3_JSON: &str = include_str!("fixtures/registry-v3.json");

const FRONTIER_TAGS: [(&str, &str); 4] = [
    ("greenfield_architecture", "tag_greenfield_architecture"),
    ("formal_specification", "tag_formal_specification"),
    ("formal_verification", "tag_formal_verification"),
    ("security_critical_core", "tag_security_critical_core"),
];

const ROUTE_RECORD_V1_LINE_WRITTEN_BEFORE_S26: &str = r#"{"candidates":[],"decided_at":"2026-12-16T12:00:00Z","engine_tier":null,"family":"release_notes.draft","inputs":{"attempt_ids":[],"disqualification_ids":[],"policy_sha256":"7463dfdb6431ee018e40611867abfbae81710020a68a6e4eabd9f0d77a568b9a","registry_sha256":"f98c8d45b7030807af69a4098900014a2c6533094f5ecced7a105fc18d43d96d","task_sha256":"63a2c512e9f024b2830ef65b47acbd7e4375d6e206913b91dabb4b92df83d9e4"},"inputs_sha256":"d0b4bd84382e125004bdb83b58c696e4c48f785d8cc74c418023fc17a72bf0a7","record_sha256":"47f5d0f662a35b45e11ca7cbc6e55efb6ccae197b6c9704e874b7ea0f668bca1","route":{"assigned_tier":"outrider-scout","handoff_context":null,"requires_approval":false,"schema_version":"tier-drop.route/1","stage":"dispatch_to_outrider","tier_drop_proof":{"specialized_slm_exclusion":"specialised: no_provisioned_candidates: no specialised model serves shape `generate` for family `release_notes.draft`; tailored: no_provisioned_candidates: no tailored model serves shape `generate` for family `release_notes.draft`","system_1_exclusion":"system_one: shape_mismatch: task shape `generate` is not a decision shape (classify, choose, route, yes_no)"},"triggers":["pre_llm_tiers_excluded","no_stage_1_inputs"]},"route_id":"rt-d0b4bd84382e1250","schema_version":"tier-drop.route_record/1","stage0":[{"detail":"task shape `generate` is not a decision shape (classify, choose, route, yes_no)","reason":"shape_mismatch","status":"excluded","tier":"system_one"},{"detail":"no specialised model serves shape `generate` for family `release_notes.draft`","reason":"no_provisioned_candidates","status":"excluded","tier":"specialised"},{"detail":"no tailored model serves shape `generate` for family `release_notes.draft`","reason":"no_provisioned_candidates","status":"excluded","tier":"tailored"}],"task_id":"t-generate","triggers":["pre_llm_tiers_excluded","no_stage_1_inputs"]}"#;

const ROUTE_RECORD_V2_LINE_WRITTEN_BEFORE_S26: &str = r#"{"candidates":[],"decided_at":"2026-12-16T12:00:00Z","decision_evidence":[],"engine_tier":null,"family":"ticket.priority","inputs":{"attempt_ids":[],"decision_evidence_sha256":"1d6b7467c1b446fe51b2e71039580e4e60d2c2cf65c672407cd3764ffb07b38c","disqualification_ids":[],"policy_sha256":"7463dfdb6431ee018e40611867abfbae81710020a68a6e4eabd9f0d77a568b9a","registry_sha256":"f98c8d45b7030807af69a4098900014a2c6533094f5ecced7a105fc18d43d96d","task_sha256":"f3eac1ff0d804e38429c77eda84cb502ed9c128993f9bcb4dbece5f312230ea7"},"inputs_sha256":"3d3d92c981a671d3b6131496463fe830138cf7647b008e61b4e958a382f9f156","record_sha256":"850c190159bf86037e5958ca266bdf0c0f6a1ca329a7374d0f99ef45c71f1059","route":{"assigned_tier":"outrider-scout","handoff_context":null,"requires_approval":false,"schema_version":"tier-drop.route/1","stage":"dispatch_to_outrider","tier_drop_proof":{"specialized_slm_exclusion":"specialised: no_provisioned_candidates: no specialised model serves shape `classify` for family `ticket.priority`; tailored: no_provisioned_candidates: no tailored model serves shape `classify` for family `ticket.priority`","system_1_exclusion":"system_one: decision_evidence_not_qualified: jev: no_counting_aggregate (decision_evidence.question_for_family has no entry for family `ticket.priority`); laya: no_counting_aggregate (decision_evidence.question_for_family has no entry for family `ticket.priority`)"},"triggers":["pre_llm_tiers_excluded","no_stage_1_inputs"]},"route_id":"rt-3d3d92c981a671d3","schema_version":"tier-drop.route_record/2","stage0":[{"detail":"jev: no_counting_aggregate (decision_evidence.question_for_family has no entry for family `ticket.priority`); laya: no_counting_aggregate (decision_evidence.question_for_family has no entry for family `ticket.priority`)","reason":"decision_evidence_not_qualified","status":"excluded","tier":"system_one"},{"detail":"no specialised model serves shape `classify` for family `ticket.priority`","reason":"no_provisioned_candidates","status":"excluded","tier":"specialised"},{"detail":"no tailored model serves shape `classify` for family `ticket.priority`","reason":"no_provisioned_candidates","status":"excluded","tier":"tailored"}],"task_id":"t-classify","triggers":["pre_llm_tiers_excluded","no_stage_1_inputs"]}"#;

fn now() -> UtcInstant {
    UtcInstant::parse("2026-12-16T12:00:00Z").expect("a fixed UTC instant")
}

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
        "qos": { "availability_min": 0.9, "p95_latency_max_ms": 10000, "error_rate_max": 0.1 },
        "review": "strict",
        "metadata": {},
        "created_at": "2026-10-19T10:00:00Z"
    }))
    .unwrap()
}

fn task_generate() -> Task {
    task("t-generate", "release_notes.draft", "generate")
}

fn task_classify() -> Task {
    task("t-classify", "ticket.priority", "classify")
}

fn metrics(named_file_count: u32, dependency_fan_out: u32, tags: &[&str]) -> Value {
    json!({
        "named_file_count": named_file_count,
        "dependency_fan_out": dependency_fan_out,
        "tags": tags
    })
}

fn probe(core_success_bp: u64) -> Value {
    json!({ "probe_id": "probe-qwen-3.8-27b", "core_success_bp": core_success_bp })
}

fn parse_inputs(v: Value) -> Result<PreDispatchInputs, String> {
    serde_json::from_value(v).map_err(|e| e.to_string())
}

fn inputs(static_metrics: Option<Value>, probe: Option<Value>) -> PreDispatchInputs {
    let mut v = json!({ "schema_version": ROUTE_INPUTS_V1 });
    if let Some(m) = static_metrics {
        v["static_metrics"] = m;
    }
    if let Some(p) = probe {
        v["probe"] = p;
    }
    parse_inputs(v).expect("valid route inputs")
}

fn flash_extreme() -> Value {
    metrics(1, 0, &["exact_change_specified"])
}

fn registry_v3_value() -> Value {
    serde_json::from_str(REGISTRY_V3_JSON).unwrap()
}

fn registry_of(v: Value) -> Registry {
    serde_json::from_value(v).unwrap()
}

fn without(mut v: Value, keep: impl Fn(&Value) -> bool) -> Value {
    v["models"].as_array_mut().unwrap().retain(|m| keep(m));
    v
}

fn is_flash(m: &Value) -> bool {
    m["tier"] == "cheap_generalist"
}

fn has_execution_tier(m: &Value, execution_tier: &str) -> bool {
    m["tier"] == "frontier" && m["execution_tier"] == execution_tier
}

fn route_in(
    task: &Task,
    registry: &Registry,
    dqs: &[Disqualification],
    attempts: &[Attempt],
    policy: &Policy,
    pre_dispatch: Option<&PreDispatchInputs>,
) -> RouteOutcome {
    route_with_inputs(
        task,
        registry,
        dqs,
        attempts,
        policy,
        RouteEvidence::default(),
        pre_dispatch,
        now(),
    )
}

fn routed(outcome: RouteOutcome) -> RouteDecision {
    match outcome {
        RouteOutcome::Routed(d) => *d,
        RouteOutcome::Refused { issues, skipped } => {
            panic!("expected a route, got refused: {issues:?} {skipped:?}")
        }
    }
}

fn refused_codes(outcome: RouteOutcome) -> Vec<(String, String)> {
    match outcome {
        RouteOutcome::Refused { issues, .. } => {
            issues.into_iter().map(|i| (i.code, i.message)).collect()
        }
        RouteOutcome::Routed(d) => panic!("expected a refusal, got {:?}", d.route),
    }
}

fn generate_on_example(pre_dispatch: &PreDispatchInputs) -> RouteDecision {
    routed(route_in(
        &task_generate(),
        &Registry::example(),
        &[],
        &[],
        &Policy::default(),
        Some(pre_dispatch),
    ))
}

fn tier_of(d: &RouteDecision) -> (Stage, AssignedTier) {
    (d.route.stage, d.route.assigned_tier)
}

fn single_ids(candidates: &[Candidate]) -> Vec<String> {
    candidates
        .iter()
        .map(|c| match c {
            Candidate::Single { model_id, .. } => model_id.clone(),
            other => panic!("expected a single, got {other:?}"),
        })
        .collect()
}

fn singles_only(candidates: &[Candidate]) -> Vec<Candidate> {
    candidates
        .iter()
        .filter(|c| matches!(c, Candidate::Single { .. }))
        .cloned()
        .collect()
}

fn plan_try(plan: Plan) -> (Tier, Vec<Candidate>) {
    match plan {
        Plan::Try {
            tier, candidates, ..
        } => (tier, candidates),
        Plan::Exhausted { skipped } => panic!("expected a plan, got exhausted: {skipped:?}"),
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

fn failed_attempt(task: &Task, id: &str, model: &str, level: &str, tier: &str) -> Attempt {
    serde_json::from_value(json!({
        "schema_version": "tier-drop.attempt/2",
        "attempt_id": id,
        "task_id": task.task_id,
        "family": task.family,
        "tier": tier,
        "candidate": { "kind": "single", "model_id": model, "reasoning_level": level },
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

fn rendered(triggers: &[Trigger]) -> Vec<String> {
    triggers.iter().map(|t| t.render()).collect()
}

#[test]
fn each_frontier_tag_alone_gives_frontier() {
    for (tag, trigger) in FRONTIER_TAGS {
        let d = generate_on_example(&inputs(Some(metrics(9, 9, &[tag])), None));
        assert_eq!(
            tier_of(&d),
            (Stage::PreDispatchExtreme, AssignedTier::Frontier),
            "{tag}"
        );
        assert_eq!(d.engine_tier, Some(Tier::Frontier));
        assert_eq!(
            d.route.triggers,
            vec!["pre_llm_tiers_excluded".to_string(), trigger.to_string()]
        );
        assert!(validate_route(&d.route).is_empty());
    }
    let d = generate_on_example(&inputs(
        Some(metrics(9, 9, &["exact_change_specified"])),
        None,
    ));
    assert_eq!(tier_of(&d).1, AssignedTier::OutriderScout);
}

#[test]
fn core_success_bp_500_gives_frontier_and_501_does_not() {
    let at = generate_on_example(&inputs(None, Some(probe(500))));
    assert_eq!(
        tier_of(&at),
        (Stage::PreDispatchExtreme, AssignedTier::Frontier)
    );
    assert_eq!(
        at.route.triggers,
        vec![
            "pre_llm_tiers_excluded".to_string(),
            "probe_core_near_zero: core_success_bp=500".to_string()
        ]
    );
    assert_eq!(
        at.triggers[1],
        Trigger::ProbeCoreNearZero {
            core_success_bp: BasisPoints::try_from(500u64).unwrap()
        }
    );
    let zero = generate_on_example(&inputs(None, Some(probe(0))));
    assert_eq!(tier_of(&zero).1, AssignedTier::Frontier);
    let above = generate_on_example(&inputs(None, Some(probe(501))));
    assert_eq!(
        tier_of(&above),
        (Stage::DispatchToOutrider, AssignedTier::OutriderScout)
    );
    assert_eq!(
        above.route.triggers,
        vec!["pre_llm_tiers_excluded", "not_extreme"]
    );
}

#[test]
fn flash_named_file_boundary() {
    let one = generate_on_example(&inputs(
        Some(metrics(1, 0, &["exact_change_specified"])),
        None,
    ));
    assert_eq!(
        tier_of(&one),
        (Stage::PreDispatchExtreme, AssignedTier::Flash)
    );
    assert_eq!(
        one.route.triggers,
        vec![
            "pre_llm_tiers_excluded",
            "single_named_file",
            "zero_fan_out",
            "exact_change_specified"
        ]
    );
    assert_eq!(one.engine_tier, Some(Tier::CheapGeneralist));
    let two = generate_on_example(&inputs(
        Some(metrics(2, 0, &["exact_change_specified"])),
        None,
    ));
    assert_eq!(tier_of(&two).1, AssignedTier::OutriderScout);
    let none = generate_on_example(&inputs(
        Some(metrics(0, 0, &["exact_change_specified"])),
        None,
    ));
    assert_eq!(tier_of(&none).1, AssignedTier::OutriderScout);
}

#[test]
fn flash_fan_out_boundary() {
    let zero = generate_on_example(&inputs(
        Some(metrics(1, 0, &["exact_change_specified"])),
        None,
    ));
    assert_eq!(tier_of(&zero).1, AssignedTier::Flash);
    let one = generate_on_example(&inputs(
        Some(metrics(1, 1, &["exact_change_specified"])),
        None,
    ));
    assert_eq!(
        tier_of(&one),
        (Stage::DispatchToOutrider, AssignedTier::OutriderScout)
    );
    assert_eq!(
        one.route.triggers,
        vec!["pre_llm_tiers_excluded", "not_extreme"]
    );
}

#[test]
fn missing_exact_change_specified_gives_outrider_scout() {
    let d = generate_on_example(&inputs(Some(metrics(1, 0, &[])), None));
    assert_eq!(
        tier_of(&d),
        (Stage::DispatchToOutrider, AssignedTier::OutriderScout)
    );
    assert!(d.candidates.is_empty());
    assert_eq!(d.engine_tier, None);
}

#[test]
fn probe_never_gates_flash() {
    for bp in [9999, 501, 10000] {
        let d = generate_on_example(&inputs(Some(flash_extreme()), Some(probe(bp))));
        assert_eq!(
            tier_of(&d),
            (Stage::PreDispatchExtreme, AssignedTier::Flash),
            "core_success_bp {bp}"
        );
    }
}

#[test]
fn probe_without_metrics_never_gives_flash() {
    let d = generate_on_example(&inputs(None, Some(probe(9999))));
    assert_eq!(
        tier_of(&d),
        (Stage::DispatchToOutrider, AssignedTier::OutriderScout)
    );
    assert_eq!(
        d.route.triggers,
        vec!["pre_llm_tiers_excluded", "not_extreme"]
    );
}

#[test]
fn frontier_tag_beats_flash_conditions() {
    for (tag, trigger) in FRONTIER_TAGS {
        let d = generate_on_example(&inputs(
            Some(metrics(1, 0, &["exact_change_specified", tag])),
            None,
        ));
        assert_eq!(
            tier_of(&d),
            (Stage::PreDispatchExtreme, AssignedTier::Frontier),
            "{tag}"
        );
        assert!(d.route.triggers.contains(&trigger.to_string()));
        assert!(!d.route.triggers.contains(&"single_named_file".to_string()));
    }
    let d = generate_on_example(&inputs(Some(flash_extreme()), Some(probe(100))));
    assert_eq!(tier_of(&d).1, AssignedTier::Frontier);
    assert_eq!(
        d.route.triggers,
        vec![
            "pre_llm_tiers_excluded",
            "probe_core_near_zero: core_success_bp=100"
        ]
    );
}

#[test]
fn every_tag_and_the_probe_are_listed_when_several_frontier_conditions_hold() {
    let all: Vec<&str> = FRONTIER_TAGS.iter().map(|(t, _)| *t).collect();
    let d = generate_on_example(&inputs(Some(metrics(3, 2, &all)), Some(probe(7))));
    let mut expected = vec!["pre_llm_tiers_excluded".to_string()];
    expected.extend(FRONTIER_TAGS.iter().map(|(_, t)| t.to_string()));
    expected.push("probe_core_near_zero: core_success_bp=7".to_string());
    assert_eq!(d.route.triggers, expected);
    assert_eq!(rendered(&d.triggers), d.route.triggers);
}

#[test]
fn decision_shaped_task_with_flash_extreme_metrics_still_gets_system_1() {
    for pre_dispatch in [
        inputs(Some(flash_extreme()), None),
        inputs(
            Some(metrics(
                1,
                0,
                &["exact_change_specified", "security_critical_core"],
            )),
            Some(probe(0)),
        ),
    ] {
        let d = routed(route_in(
            &task_classify(),
            &Registry::example(),
            &[],
            &[],
            &Policy::default(),
            Some(&pre_dispatch),
        ));
        assert_eq!(tier_of(&d), (Stage::TierDropGate, AssignedTier::System1));
        assert_eq!(d.route.triggers, vec!["system_1_open"]);
        assert_eq!(d.pre_dispatch.as_ref(), Some(&pre_dispatch));
    }
}

#[test]
fn flash_candidates_are_the_untried_flash_singles_in_plan_order() {
    let t = task_generate();
    let registry = Registry::example();
    let policy = Policy::default();
    let d = generate_on_example(&inputs(Some(flash_extreme()), None));
    let (tier, planned) = plan_try(plan_next(&t, &registry, &[], &[], &policy, now()));
    assert_eq!(tier, Tier::CheapGeneralist);
    assert_eq!(d.candidates, singles_only(&planned));
    assert!(d.candidates.len() > 1);
    let first = d.candidates[0].clone();
    let Candidate::Single {
        model_id,
        reasoning_level,
    } = &first
    else {
        panic!("a single")
    };
    let tried = failed_attempt(&t, "a-first", model_id, reasoning_level, "cheap_generalist");
    let after = routed(route_in(
        &t,
        &registry,
        &[],
        std::slice::from_ref(&tried),
        &policy,
        Some(&inputs(Some(flash_extreme()), None)),
    ));
    assert_eq!(after.candidates, d.candidates[1..].to_vec());
}

#[test]
fn frontier_candidates_are_the_frontier_singles_in_plan_order() {
    let t = task_generate();
    let registry = Registry::example();
    let policy = Policy::default();
    let d = generate_on_example(&inputs(
        Some(metrics(4, 4, &["greenfield_architecture"])),
        None,
    ));
    let dqs = [dq(&t.family, Tier::CheapGeneralist, "dq-cheap")];
    let (tier, planned) = plan_try(plan_next(&t, &registry, &dqs, &[], &policy, now()));
    assert_eq!(tier, Tier::Frontier);
    assert_eq!(d.candidates, singles_only(&planned));
    assert!(!d.candidates.is_empty());
}

#[test]
fn move_up_skips_empty_core_to_frontier() {
    let v = without(registry_v3_value(), |m| {
        !is_flash(m) && !has_execution_tier(m, "core")
    });
    let registry = registry_of(v);
    let d = routed(route_in(
        &task_generate(),
        &registry,
        &[],
        &[],
        &Policy::default(),
        Some(&inputs(Some(flash_extreme()), None)),
    ));
    assert_eq!(
        tier_of(&d),
        (Stage::PreDispatchExtreme, AssignedTier::Frontier)
    );
    assert_eq!(d.engine_tier, Some(Tier::Frontier));
    assert_eq!(
        d.route.triggers,
        vec![
            "pre_llm_tiers_excluded",
            "single_named_file",
            "zero_fan_out",
            "exact_change_specified",
            "assigned_tier_empty_moved_up: flash",
            "assigned_tier_empty_moved_up: core"
        ]
    );
    assert_eq!(
        &d.triggers[4..],
        &[
            Trigger::AssignedTierEmptyMovedUp {
                tier: ExecutionTier::Flash
            },
            Trigger::AssignedTierEmptyMovedUp {
                tier: ExecutionTier::Core
            }
        ]
    );
    let mut ids = single_ids(&d.candidates);
    ids.sort();
    ids.dedup();
    assert_eq!(ids, vec!["gpt-6.1-sol", "opus-5.5"]);
    let (tier, planned) = plan_try(plan_next(
        &task_generate(),
        &registry,
        &[],
        &[],
        &Policy::default(),
        now(),
    ));
    assert_eq!(tier, Tier::Frontier);
    assert_eq!(d.candidates, singles_only(&planned));
}

#[test]
fn move_up_from_empty_flash_to_fitting_core_gives_core_at_pre_dispatch_extreme() {
    let v = without(registry_v3_value(), |m| !is_flash(m));
    let registry = registry_of(v);
    let t = task_generate();
    let pre_dispatch = inputs(Some(flash_extreme()), None);
    let d = routed(route_in(
        &t,
        &registry,
        &[],
        &[],
        &Policy::default(),
        Some(&pre_dispatch),
    ));
    assert_eq!(tier_of(&d), (Stage::PreDispatchExtreme, AssignedTier::Core));
    assert_eq!(d.engine_tier, Some(Tier::Frontier));
    assert_eq!(
        d.route.triggers,
        vec![
            "pre_llm_tiers_excluded",
            "single_named_file",
            "zero_fan_out",
            "exact_change_specified",
            "assigned_tier_empty_moved_up: flash"
        ]
    );
    assert_eq!(
        d.triggers.last(),
        Some(&Trigger::AssignedTierEmptyMovedUp {
            tier: ExecutionTier::Flash
        })
    );
    let mut ids = single_ids(&d.candidates);
    ids.sort();
    ids.dedup();
    assert_eq!(ids, vec!["glm-5.3", "kimi-k3", "mistral-4", "qwen-3.8-max"]);
    assert!(validate_route(&d.route).is_empty());
    let rec = RouteRecord::new(
        &t,
        &d,
        RouteInputs::of(&t, &registry, &Policy::default(), &[], &[]),
        "2026-12-16T12:00:00Z",
    );
    assert!(validate_route_record(&rec).is_empty());
    let back: RouteRecord = serde_json::from_value(serde_json::to_value(&rec).unwrap()).unwrap();
    assert_eq!(back, rec);
}

#[test]
fn move_up_never_reaches_frontier_elite() {
    let v = without(registry_v3_value(), |m| {
        !has_execution_tier(m, "core") && !has_execution_tier(m, "frontier")
    });
    let registry = registry_of(v);
    assert!(registry.models.iter().any(|m| m.is_frontier_elite()));
    let t = task_generate();
    let tried: Vec<Attempt> = registry
        .models
        .iter()
        .filter(|m| m.tier == Tier::CheapGeneralist)
        .flat_map(|m| {
            m.reasoning_levels
                .iter()
                .map(|l| {
                    failed_attempt(&t, &format!("a-{}-{l}", m.id), &m.id, l, "cheap_generalist")
                })
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(tried.len(), 6);
    let issues = refused_codes(route_in(
        &t,
        &registry,
        &[],
        &tried,
        &Policy::default(),
        Some(&inputs(Some(flash_extreme()), None)),
    ));
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].0, "no_llm_candidate");
    assert!(issues[0].1.contains("flash"), "{issues:?}");
    assert!(issues[0].1.contains("frontier-elite"), "{issues:?}");
    for frontier_tag in [
        inputs(Some(metrics(5, 5, &["formal_verification"])), None),
        inputs(None, Some(probe(10))),
    ] {
        let issues = refused_codes(route_in(
            &t,
            &registry,
            &[],
            &tried,
            &Policy::default(),
            Some(&frontier_tag),
        ));
        assert_eq!(issues[0].0, "no_llm_candidate", "{issues:?}");
    }
}

#[test]
fn frontier_assignment_with_no_frontier_model_gets_no_route() {
    let v = without(registry_v3_value(), |m| !has_execution_tier(m, "frontier"));
    let registry = registry_of(v);
    assert!(registry
        .models
        .iter()
        .any(|m| m.tier == Tier::CheapGeneralist));
    assert!(registry
        .models
        .iter()
        .any(|m| m.effective_execution_tier() == ExecutionTier::Core));
    let t = task_generate();
    let (tier, _) = plan_try(plan_next(
        &t,
        &registry,
        &[],
        &[],
        &Policy::default(),
        now(),
    ));
    assert_eq!(tier, Tier::CheapGeneralist);
    let issues = refused_codes(route_in(
        &t,
        &registry,
        &[],
        &[],
        &Policy::default(),
        Some(&inputs(
            Some(metrics(
                1,
                0,
                &["exact_change_specified", "security_critical_core"],
            )),
            None,
        )),
    ));
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].0, "no_llm_candidate");
    assert!(issues[0].1.contains("`frontier`"), "{issues:?}");
    let flash = routed(route_in(
        &t,
        &registry,
        &[],
        &[],
        &Policy::default(),
        Some(&inputs(Some(flash_extreme()), None)),
    ));
    assert_eq!(tier_of(&flash).1, AssignedTier::Flash);
}

#[test]
fn a_disqualified_engine_tier_has_no_candidate_for_its_execution_tier() {
    let t = task_generate();
    let dqs = [dq(&t.family, Tier::CheapGeneralist, "dq-cheap")];
    let d = routed(route_in(
        &t,
        &Registry::example(),
        &dqs,
        &[],
        &Policy::default(),
        Some(&inputs(Some(flash_extreme()), None)),
    ));
    assert_eq!(tier_of(&d).1, AssignedTier::Frontier);
    assert!(d
        .route
        .triggers
        .contains(&"assigned_tier_empty_moved_up: flash".to_string()));
}

#[test]
fn core_success_bp_10001_is_refused_at_parse() {
    let ok = parse_inputs(json!({ "schema_version": ROUTE_INPUTS_V1, "probe": probe(10000) }));
    assert!(ok.is_ok(), "{ok:?}");
    for bp in [10001u64, 65535, 70000] {
        let e = parse_inputs(json!({ "schema_version": ROUTE_INPUTS_V1, "probe": probe(bp) }))
            .unwrap_err();
        assert!(e.contains("probe.core_success_bp"), "{e}");
        assert!(e.contains(&bp.to_string()) && e.contains("10000"), "{e}");
    }
    assert!(BasisPoints::try_from(10001u64).is_err());
    assert_eq!(BasisPoints::try_from(10000u64).unwrap().get(), 10000);
}

#[test]
fn route_inputs_parse_strictly() {
    let refusals = [
        json!({ "schema_version": "tier-drop.route_inputs/2" }),
        json!({}),
        json!({ "schema_version": ROUTE_INPUTS_V1, "surprise": 1 }),
        json!({ "schema_version": ROUTE_INPUTS_V1, "static_metrics": { "named_file_count": 1, "dependency_fan_out": 0, "tags": [], "extra": 1 } }),
        json!({ "schema_version": ROUTE_INPUTS_V1, "static_metrics": metrics(1, 0, &["trivial"]) }),
        json!({ "schema_version": ROUTE_INPUTS_V1, "static_metrics": { "named_file_count": 1, "tags": [] } }),
        json!({ "schema_version": ROUTE_INPUTS_V1, "static_metrics": metrics(1, 0, &[]), "probe": { "probe_id": "", "core_success_bp": 5 } }),
        json!({ "schema_version": ROUTE_INPUTS_V1, "probe": { "probe_id": "p", "core_success_bp": 5, "success_bp": 5 } }),
        json!({ "schema_version": ROUTE_INPUTS_V1, "probe": { "probe_id": "p", "core_success_bp": -1 } }),
        json!({ "schema_version": ROUTE_INPUTS_V1, "static_metrics": { "named_file_count": -1, "dependency_fan_out": 0, "tags": [] } }),
    ];
    for v in refusals {
        assert!(parse_inputs(v.clone()).is_err(), "{v}");
    }
    let newer = parse_inputs(json!({ "schema_version": "tier-drop.route_inputs/2" })).unwrap_err();
    assert!(
        newer.contains("tier-drop.route_inputs/2") && newer.contains(ROUTE_INPUTS_V1),
        "{newer}"
    );
    let tags: Vec<&str> = TaskTag::ALL.iter().map(|t| t.as_str()).collect();
    let all = inputs(Some(metrics(1, 0, &tags)), Some(probe(42)));
    assert_eq!(
        all.static_metrics.as_ref().unwrap().tags,
        TaskTag::ALL.to_vec()
    );
    let back = serde_json::to_value(&all).unwrap();
    assert_eq!(back["probe"]["core_success_bp"], 42);
    assert_eq!(parse_inputs(back).unwrap(), all);
    let empty = inputs(None, None);
    assert!(!empty.supplied());
    assert!(inputs(None, Some(probe(1))).supplied());
}

#[test]
fn no_inputs_and_empty_inputs_keep_no_stage_1_inputs() {
    let t = task_generate();
    let registry = Registry::example();
    let policy = Policy::default();
    let plain = routed(route(&t, &registry, &[], &[], &policy, now()));
    let empty = routed(route_in(
        &t,
        &registry,
        &[],
        &[],
        &policy,
        Some(&inputs(None, None)),
    ));
    for d in [&plain, &empty] {
        assert_eq!(
            tier_of(d),
            (Stage::DispatchToOutrider, AssignedTier::OutriderScout)
        );
        assert_eq!(
            d.route.triggers,
            vec!["pre_llm_tiers_excluded", "no_stage_1_inputs"]
        );
    }
    assert_eq!(plain.pre_dispatch, None);
    assert_eq!(empty.pre_dispatch, Some(inputs(None, None)));
    let via_evidence = routed(route_with_evidence(
        &t,
        &registry,
        &[],
        &[],
        &policy,
        RouteEvidence::default(),
        now(),
    ));
    assert_eq!(via_evidence, plain);
}

fn policy_of(version: &str) -> Policy {
    let mut v = serde_json::to_value(Policy::default()).unwrap();
    v["schema_version"] = json!(version);
    let obj = v.as_object_mut().unwrap();
    obj.remove("route");
    if version != POLICY_V4 {
        obj.remove("freshness");
    }
    if version != POLICY_V4 && version != POLICY_V3 {
        obj.remove("decision_evidence");
    }
    if version == POLICY_V1 {
        let d = obj.get_mut("disqualify").unwrap().as_object_mut().unwrap();
        d.remove("threshold_basis");
        d.remove("confidence");
    }
    serde_json::from_value(v).unwrap()
}

#[test]
fn older_policies_read_with_the_default_threshold() {
    let default = Policy::default();
    assert_eq!(default.schema_version, POLICY_V5);
    assert_eq!(
        default.route().probe_core_near_zero_bp.get(),
        PROBE_CORE_NEAR_ZERO_BP_GUESS
    );
    let t = task_generate();
    let registry = Registry::example();
    for version in [POLICY_V1, POLICY_V2, POLICY_V3, POLICY_V4] {
        let p = policy_of(version);
        assert_eq!(p.route, None, "{version}");
        assert_eq!(p.route().probe_core_near_zero_bp.get(), 500, "{version}");
        let at = routed(route_in(
            &t,
            &registry,
            &[],
            &[],
            &p,
            Some(&inputs(None, Some(probe(500)))),
        ));
        assert_eq!(tier_of(&at).1, AssignedTier::Frontier, "{version}");
        let above = routed(route_in(
            &t,
            &registry,
            &[],
            &[],
            &p,
            Some(&inputs(None, Some(probe(501)))),
        ));
        assert_eq!(tier_of(&above).1, AssignedTier::OutriderScout, "{version}");
        let mut with_route = serde_json::to_value(&p).unwrap();
        with_route["route"] = json!({ "probe_core_near_zero_bp": 500 });
        let e = serde_json::from_value::<Policy>(with_route)
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("cannot carry route") && e.contains(POLICY_V5),
            "{e}"
        );
    }
    let mut tighter = serde_json::to_value(&default).unwrap();
    tighter["route"]["probe_core_near_zero_bp"] = json!(300);
    let tighter: Policy = serde_json::from_value(tighter).unwrap();
    let d = routed(route_in(
        &t,
        &registry,
        &[],
        &[],
        &tighter,
        Some(&inputs(None, Some(probe(400)))),
    ));
    assert_eq!(tier_of(&d).1, AssignedTier::OutriderScout);
    let d = routed(route_in(
        &t,
        &registry,
        &[],
        &[],
        &tighter,
        Some(&inputs(None, Some(probe(300)))),
    ));
    assert_eq!(tier_of(&d).1, AssignedTier::Frontier);
    let mut missing = serde_json::to_value(&default).unwrap();
    missing.as_object_mut().unwrap().remove("route");
    let e = serde_json::from_value::<Policy>(missing)
        .unwrap_err()
        .to_string();
    assert!(e.contains(POLICY_V5) && e.contains("route"), "{e}");
    let mut too_high = serde_json::to_value(&default).unwrap();
    too_high["route"]["probe_core_near_zero_bp"] = json!(10001);
    let e = serde_json::from_value::<Policy>(too_high)
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("route.probe_core_near_zero_bp") && e.contains("10001"),
        "{e}"
    );
    let mut newer = serde_json::to_value(&default).unwrap();
    newer["schema_version"] = json!("tier-drop.policy/6");
    let e = serde_json::from_value::<Policy>(newer)
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("tier-drop.policy/6") && e.contains(POLICY_V5),
        "{e}"
    );
}

fn record_with(pre_dispatch: Option<&PreDispatchInputs>) -> RouteRecord {
    let t = task_generate();
    let registry = Registry::example();
    let policy = Policy::default();
    let d = routed(route_in(&t, &registry, &[], &[], &policy, pre_dispatch));
    RouteRecord::new(
        &t,
        &d,
        RouteInputs::of(&t, &registry, &policy, &[], &[]),
        "2026-12-16T12:00:00Z",
    )
}

#[test]
fn route_record_v4_carries_route_inputs_and_round_trips() {
    let pre_dispatch = inputs(Some(flash_extreme()), Some(probe(7000)));
    let rec = record_with(Some(&pre_dispatch));
    assert_eq!(rec.schema_version, ROUTE_RECORD_V4);
    assert_eq!(rec.inputs.route_inputs.as_ref(), Some(&pre_dispatch));
    assert_eq!(rec.route.assigned_tier, AssignedTier::Flash);
    let v = serde_json::to_value(&rec).unwrap();
    assert_eq!(
        v["inputs"]["route_inputs"],
        serde_json::to_value(&pre_dispatch).unwrap()
    );
    assert_eq!(tier_drop_core::record_sha256(&v), rec.record_sha256);
    assert_eq!(
        rec.inputs_sha256,
        tier_drop_core::sha256_hex(tier_drop_core::canonical_json(&v["inputs"]).as_bytes())
    );
    let back: RouteRecord = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(back, rec);
    assert!(validate_route_record(&rec).is_empty());
    let other = record_with(Some(&inputs(Some(flash_extreme()), Some(probe(7001)))));
    assert_ne!(other.route_id, rec.route_id);
    assert_ne!(record_with(None).route_id, rec.route_id);
    let moved = record_with(Some(&inputs(None, Some(probe(3)))));
    assert_eq!(moved.schema_version, ROUTE_RECORD_V4);
    let mv = serde_json::to_value(&moved).unwrap();
    assert_eq!(
        mv["triggers"][1],
        json!({ "probe_core_near_zero": { "core_success_bp": 3 } })
    );
    assert_eq!(serde_json::from_value::<RouteRecord>(mv).unwrap(), moved);
    let mut without_inputs = v.clone();
    without_inputs["inputs"]
        .as_object_mut()
        .unwrap()
        .remove("route_inputs");
    let e = serde_json::from_value::<RouteRecord>(without_inputs)
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("inputs.route_inputs") && e.contains(ROUTE_RECORD_V4),
        "{e}"
    );
    let mut newer = v;
    newer["schema_version"] = json!("tier-drop.route_record/5");
    let e = serde_json::from_value::<RouteRecord>(newer)
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("tier-drop.route_record/5") && e.contains(ROUTE_RECORD_V4),
        "{e}"
    );
}

#[test]
fn route_record_v1_lines_still_read() {
    for (line, version) in [
        (ROUTE_RECORD_V1_LINE_WRITTEN_BEFORE_S26, ROUTE_RECORD_V1),
        (ROUTE_RECORD_V2_LINE_WRITTEN_BEFORE_S26, ROUTE_RECORD_V2),
    ] {
        let value: Value = serde_json::from_str(line).unwrap();
        let rec: RouteRecord = serde_json::from_str(line).unwrap();
        assert_eq!(rec.schema_version, version);
        assert_eq!(serde_json::to_value(&rec).unwrap(), value);
        assert_eq!(tier_drop_core::record_sha256(&value), rec.record_sha256);
        assert!(validate_route_record(&rec).is_empty());
        assert_eq!(
            rec.triggers,
            vec![Trigger::PreLlmTiersExcluded, Trigger::NoStage1Inputs]
        );
        let mut with_inputs = value.clone();
        with_inputs["inputs"]["route_inputs"] =
            serde_json::to_value(inputs(Some(flash_extreme()), None)).unwrap();
        let e = serde_json::from_value::<RouteRecord>(with_inputs)
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("cannot carry inputs.route_inputs") && e.contains(ROUTE_RECORD_V4),
            "{e}"
        );
        let mut with_trigger = value.clone();
        with_trigger["triggers"] = json!(["pre_llm_tiers_excluded", "not_extreme"]);
        let e = serde_json::from_value::<RouteRecord>(with_trigger)
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("not_extreme") && e.contains(ROUTE_RECORD_V4),
            "{e}"
        );
    }
    let t = task_classify();
    let registry = Registry::example();
    let policy = Policy::default();
    let facts = RouteFacts {
        routes: Vec::new(),
        quarantined: Vec::new(),
    };
    let d = routed(route_with_evidence(
        &t,
        &registry,
        &[],
        &[],
        &policy,
        RouteEvidence {
            decision_evidence: None,
            routes: Some(&facts),
        },
        now(),
    ));
    let v3 = RouteRecord::new(
        &t,
        &d,
        RouteInputs::of(&t, &registry, &policy, &[], &[]),
        "2026-12-16T12:00:00Z",
    );
    assert_eq!(v3.schema_version, ROUTE_RECORD_V3);
    let v = serde_json::to_value(&v3).unwrap();
    assert_eq!(
        serde_json::from_value::<RouteRecord>(v.clone()).unwrap(),
        v3
    );
    let mut with_inputs = v;
    with_inputs["inputs"]["route_inputs"] =
        serde_json::to_value(inputs(None, Some(probe(1)))).unwrap();
    let e = serde_json::from_value::<RouteRecord>(with_inputs)
        .unwrap_err()
        .to_string();
    assert!(
        e.contains(ROUTE_RECORD_V3) && e.contains(ROUTE_RECORD_V4),
        "{e}"
    );
}
