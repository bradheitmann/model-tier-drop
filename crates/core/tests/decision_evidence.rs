use serde_json::{json, Value};
use tier_drop_core::decision_evidence::{
    DecisionEvidence, DecisionEvidencePolicy, Fraction, NotQualified, Scoring, Split,
};
use tier_drop_core::policy::{
    POLICY_V3, POLICY_V5, S1_MIN_ACCURACY_LOWER_GUESS, S1_MIN_COVERAGE_GUESS,
};
use tier_drop_core::route::{
    route, route_with_decision_evidence, validate_route_record, AssignedTier,
    DecisionEvidenceExclusion, ExclusionCause, RouteDecision, RouteInputs, RouteOutcome,
    RouteRecord, Stage0Status, ROUTE_RECORD_V1, ROUTE_RECORD_V2,
};
use tier_drop_core::{
    Candidate, Disqualification, DisqualificationReason, Policy, Registry, Task, Tier,
    DISQUALIFICATION_SCHEMA_VERSION,
};

const FAMILY: &str = "ticket.priority";
const QUESTION: &str = "ticket-priority";
const JEV_CARD: &str = "model-atlas:jev@2026.12.16-2";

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
    task("t-classify", FAMILY, "classify")
}

fn task_generate() -> Task {
    task("t-generate", "release_notes.draft", "generate")
}

fn task_invoice() -> Task {
    task("t-invoice", "invoice.total_extract", "extract")
}

fn registry_with_jev_card() -> Registry {
    let mut r = Registry::example();
    let jev = r.models.iter_mut().find(|m| m.id == "jev").unwrap();
    jev.atlas_ref = Some(JEV_CARD.to_string());
    r
}

fn fraction(text: &str) -> Fraction {
    Fraction::try_from(text.to_string()).unwrap()
}

fn evidence_policy(min_lower: &str, min_coverage: &str, required: bool) -> Policy {
    Policy {
        decision_evidence: Some(DecisionEvidencePolicy {
            required,
            min_accuracy_lower: fraction(min_lower),
            min_coverage: fraction(min_coverage),
            question_for_family: [(FAMILY.to_string(), QUESTION.to_string())]
                .into_iter()
                .collect(),
        }),
        ..Policy::default()
    }
}

fn guessed_policy() -> Policy {
    evidence_policy(S1_MIN_ACCURACY_LOWER_GUESS, S1_MIN_COVERAGE_GUESS, false)
}

fn aggregate(edit: impl FnOnce(&mut Value)) -> Value {
    let mut v = json!({
        "abstention_rate": "0.02",
        "accuracy": "0.97",
        "brier": "0.03",
        "coverage": "0.98",
        "ece": { "bins": 10, "per_bin": [], "value": "0.02" },
        "group": {
            "cache_state": "cold",
            "endpoint": "POST /v1/systemone",
            "identity": {
                "build": "trained decision head",
                "harness": { "id": "system1-suite", "version": "0a1b2c3" },
                "model": JEV_CARD,
                "reasoning": { "level": "provider_default", "param": null },
                "route": { "provider_id": "omlx-mini", "wire_id": "jev" }
            },
            "question_id": QUESTION,
            "scoring": "trained_head",
            "source_sha256": "e".repeat(64),
            "split": "sealed_holdout",
            "structured_output": "json_schema",
            "temperature": null
        },
        "latency_ms": {
            "decision": { "p50": 40, "p95": 50 },
            "prefill": { "p50": null, "p95": null },
            "total": { "p50": 110, "p95": 200 }
        },
        "log_loss": "0.1",
        "n": 400,
        "n_answered": 392,
        "n_labeled": 392,
        "population": { "generated": 0, "logprobs": 0, "native": 400, "simulated": 0 },
        "record": "aggregate",
        "schema": "mister-clean.decision-evidence/1",
        "wilson_95": ["0.95", "0.99"]
    });
    edit(&mut v);
    v
}

fn evidence(lines: &[Value]) -> DecisionEvidence {
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    DecisionEvidence::from_jsonl(text.as_bytes()).unwrap()
}

fn routed(outcome: RouteOutcome) -> RouteDecision {
    match outcome {
        RouteOutcome::Routed(d) => *d,
        RouteOutcome::Refused { issues, skipped } => {
            panic!("expected a route, got refused: {issues:?} {skipped:?}")
        }
    }
}

fn route_classify(
    registry: &Registry,
    policy: &Policy,
    e: Option<&DecisionEvidence>,
) -> RouteDecision {
    routed(route_with_decision_evidence(
        &task_classify(),
        registry,
        &[],
        &[],
        policy,
        e,
        now(),
    ))
}

fn system_one_cause(d: &RouteDecision) -> Option<ExclusionCause> {
    let entry = d.stage0.iter().find(|e| e.tier == Tier::SystemOne).unwrap();
    entry.reason.cause()
}

fn system_one_detail(d: &RouteDecision) -> String {
    d.stage0
        .iter()
        .find(|e| e.tier == Tier::SystemOne)
        .unwrap()
        .detail
        .clone()
}

const NOT_QUALIFIED: Option<ExclusionCause> = Some(ExclusionCause::DecisionEvidence(
    DecisionEvidenceExclusion::DecisionEvidenceNotQualified,
));

fn assert_system_one_left_out(d: &RouteDecision) {
    assert_ne!(d.route.assigned_tier, AssignedTier::System1, "{d:?}");
    assert_eq!(system_one_cause(d), NOT_QUALIFIED, "{d:?}");
    let proof = d.route.tier_drop_proof.system_1_exclusion.clone().unwrap();
    assert!(
        proof.starts_with("system_one: decision_evidence_not_qualified: "),
        "{proof}"
    );
}

fn considered_jev(d: &RouteDecision) -> Vec<Vec<NotQualified>> {
    d.decision_evidence
        .as_ref()
        .unwrap()
        .considered
        .iter()
        .filter(|c| c.model_id.as_deref() == Some("jev"))
        .map(|c| c.why_not.clone())
        .collect()
}

#[test]
fn qualified_trained_head_keeps_the_model() {
    let e = evidence(&[aggregate(|_| {})]);
    let d = route_classify(&registry_with_jev_card(), &guessed_policy(), Some(&e));
    assert_eq!(d.route.assigned_tier, AssignedTier::System1);
    assert_eq!(d.engine_tier, Some(Tier::SystemOne));
    assert_eq!(d.candidates, vec![Candidate::single("jev", "none")]);
    assert_eq!(d.stage0[0].status, Stage0Status::Open);
    let report = d.decision_evidence.as_ref().unwrap();
    assert_eq!(report.sha256.as_deref(), Some(e.sha256.as_str()));
    assert_eq!(report.considered.len(), 1);
    let c = &report.considered[0];
    assert!(c.qualified);
    assert!(c.why_not.is_empty());
    assert_eq!(c.model_id.as_deref(), Some("jev"));
    assert_eq!(c.split, Split::SealedHoldout);
    assert_eq!(c.scoring, Some(Scoring::TrainedHead));
    assert_eq!(c.question_id, QUESTION);
}

#[test]
fn unqualified_system_one_is_excluded_with_its_numbers() {
    let e = evidence(&[aggregate(|v| {
        v["wilson_95"] = json!(["0.5", "0.7"]);
        v["coverage"] = json!("0.95");
    })]);
    let d = route_classify(&registry_with_jev_card(), &guessed_policy(), Some(&e));
    assert_system_one_left_out(&d);
    assert_eq!(d.route.assigned_tier, AssignedTier::OutriderScout);
    let detail = system_one_detail(&d);
    for needle in [
        "jev: question `ticket-priority`: wilson_95 lower 0.5 and coverage 0.95",
        "min_accuracy_lower 0.8",
        "min_coverage 0.9",
        "laya: no_counting_aggregate for question `ticket-priority`",
    ] {
        assert!(detail.contains(needle), "{needle} not in {detail}");
    }
    assert_eq!(
        considered_jev(&d),
        vec![vec![NotQualified::AccuracyLowerBelowFloor]]
    );
    let record = RouteRecord::new(
        &task_classify(),
        &d,
        RouteInputs::of(
            &task_classify(),
            &registry_with_jev_card(),
            &guessed_policy(),
            &[],
            &[],
        ),
        "2026-12-16T12:00:00Z",
    );
    assert_eq!(record.schema_version, ROUTE_RECORD_V2);
    assert!(validate_route_record(&record).is_empty());
    let v = serde_json::to_value(&record).unwrap();
    assert_eq!(v["stage0"][0]["reason"], "decision_evidence_not_qualified");
    assert_eq!(v["inputs"]["decision_evidence_sha256"], e.sha256.as_str());
    assert_eq!(
        v["decision_evidence"][0]["wilson_95"],
        json!(["0.5", "0.7"])
    );
    assert_eq!(v["decision_evidence"][0]["coverage"], "0.95");
    assert_eq!(v["decision_evidence"][0]["qualified"], false);
    assert_eq!(
        v["decision_evidence"][0]["why_not"],
        json!(["accuracy_lower_below_floor"])
    );
}

#[test]
fn option_scoring_never_qualifies() {
    let e = evidence(&[aggregate(|v| {
        v["group"]["scoring"] = json!("option_scoring")
    })]);
    let d = route_classify(&registry_with_jev_card(), &guessed_policy(), Some(&e));
    assert_system_one_left_out(&d);
    assert_eq!(considered_jev(&d), vec![vec![NotQualified::OptionScoring]]);
    assert!(system_one_detail(&d).contains("jev: no_counting_aggregate"));
}

#[test]
fn low_coverage_never_qualifies() {
    let e = evidence(&[aggregate(|v| {
        v["wilson_95"] = json!(["0.99", "1"]);
        v["coverage"] = json!("0.85");
    })]);
    let d = route_classify(&registry_with_jev_card(), &guessed_policy(), Some(&e));
    assert_system_one_left_out(&d);
    assert_eq!(
        considered_jev(&d),
        vec![vec![NotQualified::CoverageBelowFloor]]
    );
    assert!(system_one_detail(&d).contains("wilson_95 lower 0.99 and coverage 0.85"));
}

#[test]
fn training_split_never_counts() {
    for split in ["test", "dev"] {
        let e = evidence(&[aggregate(|v| v["group"]["split"] = json!(split))]);
        let d = route_classify(&registry_with_jev_card(), &guessed_policy(), Some(&e));
        assert_system_one_left_out(&d);
        assert_eq!(
            considered_jev(&d),
            vec![vec![NotQualified::SplitNotSealedHoldout]],
            "{split}"
        );
    }
}

#[test]
fn simulated_never_counts() {
    let e =
        evidence(&[aggregate(
            |v| {
                v["population"] =
                    json!({ "generated": 0, "logprobs": 0, "native": 399, "simulated": 1 })
            },
        )]);
    let d = route_classify(&registry_with_jev_card(), &guessed_policy(), Some(&e));
    assert_system_one_left_out(&d);
    assert_eq!(
        considered_jev(&d),
        vec![vec![NotQualified::SimulatedPopulation]]
    );
}

#[test]
fn decimal_comparison_is_exact_at_the_threshold() {
    let cases: [(&str, &str, &str, &str, bool); 8] = [
        ("0.8", "0.9", "0.8", "0.9", true),
        ("0.79999999", "0.9", "0.8", "0.9", false),
        ("0.80000001", "0.9", "0.8", "0.9", true),
        ("0.8", "0.89999999", "0.8", "0.9", false),
        ("0.8", "0.9", "0.800000000000000001", "0.9", false),
        ("0.8", "0.9", "0.8", "0.900000000000000001", false),
        ("0.80000000", "0.90", "0.8", "0.9", true),
        ("1", "1", "1", "1", true),
    ];
    for (lower, coverage, min_lower, min_coverage, qualifies) in cases {
        let e = evidence(&[aggregate(|v| {
            v["wilson_95"] = json!([lower, "1"]);
            v["coverage"] = json!(coverage);
        })]);
        let policy = evidence_policy(min_lower, min_coverage, false);
        let d = route_classify(&registry_with_jev_card(), &policy, Some(&e));
        let case =
            format!("lower {lower} coverage {coverage} against {min_lower} and {min_coverage}");
        if qualifies {
            assert_eq!(d.route.assigned_tier, AssignedTier::System1, "{case}");
            assert_eq!(
                d.candidates,
                vec![Candidate::single("jev", "none")],
                "{case}"
            );
        } else {
            assert_system_one_left_out(&d);
        }
        assert_eq!(
            d.decision_evidence.as_ref().unwrap().considered[0].qualified,
            qualifies,
            "{case}"
        );
    }
}

#[test]
fn evidence_absent_and_not_required_changes_nothing() {
    let registry = registry_with_jev_card();
    let v2: Policy = serde_json::from_value({
        let mut v = serde_json::to_value(Policy::default()).unwrap();
        v["schema_version"] = json!("tier-drop.policy/2");
        v.as_object_mut().unwrap().remove("decision_evidence");
        v.as_object_mut().unwrap().remove("freshness");
        v.as_object_mut().unwrap().remove("route");
        v
    })
    .unwrap();
    for policy in [Policy::default(), guessed_policy(), v2] {
        assert!(!policy.decision_evidence().required);
        for t in [task_classify(), task_generate(), task_invoice()] {
            let with = route_with_decision_evidence(&t, &registry, &[], &[], &policy, None, now());
            assert_eq!(with, route(&t, &registry, &[], &[], &policy, now()));
            let d = routed(with);
            assert_eq!(d.decision_evidence, None);
            let rec = RouteRecord::new(
                &t,
                &d,
                RouteInputs::of(&t, &registry, &policy, &[], &[]),
                "2026-12-16T12:00:00Z",
            );
            assert_eq!(rec.schema_version, ROUTE_RECORD_V1);
            let v = serde_json::to_value(&rec).unwrap();
            assert!(v.get("decision_evidence").is_none());
            assert!(v["inputs"].get("decision_evidence_sha256").is_none());
        }
    }
    let d = routed(route(
        &task_classify(),
        &registry,
        &[],
        &[],
        &Policy::default(),
        now(),
    ));
    assert_eq!(d.route.assigned_tier, AssignedTier::System1);
    assert_eq!(
        d.candidates,
        vec![
            Candidate::single("jev", "none"),
            Candidate::single("laya", "none")
        ]
    );
}

#[test]
fn evidence_required_and_absent_excludes_system_one() {
    let registry = registry_with_jev_card();
    let policy = evidence_policy("0.8", "0.9", true);
    let d = route_classify(&registry, &policy, None);
    assert_eq!(d.route.assigned_tier, AssignedTier::OutriderScout);
    assert_eq!(
        system_one_cause(&d),
        Some(ExclusionCause::DecisionEvidence(
            DecisionEvidenceExclusion::DecisionEvidenceMissing
        ))
    );
    let detail = system_one_detail(&d);
    assert!(
        detail.contains("jev: decision_evidence.required is true"),
        "{detail}"
    );
    assert!(
        detail.contains("laya: decision_evidence.required is true"),
        "{detail}"
    );
    let proof = d.route.tier_drop_proof.system_1_exclusion.clone().unwrap();
    assert!(
        proof.starts_with("system_one: decision_evidence_missing: "),
        "{proof}"
    );
    let report = d.decision_evidence.clone().unwrap();
    assert_eq!(report.sha256, None);
    assert!(report.considered.is_empty());
    let t = task_classify();
    let rec = RouteRecord::new(
        &t,
        &d,
        RouteInputs::of(&t, &registry, &policy, &[], &[]),
        "2026-12-16T12:00:00Z",
    );
    assert_eq!(rec.schema_version, ROUTE_RECORD_V2);
    let v = serde_json::to_value(&rec).unwrap();
    assert_eq!(v["inputs"]["decision_evidence_sha256"], Value::Null);
    assert_eq!(v["decision_evidence"], json!([]));
    assert_eq!(serde_json::from_value::<RouteRecord>(v).unwrap(), rec);

    let mut with_tool = registry.clone();
    let mut tool = with_tool
        .models
        .iter()
        .find(|m| m.id == "jev")
        .unwrap()
        .clone();
    tool.id = "priority-rules".to_string();
    tool.kind = tier_drop_core::ModelKind::DeterministicTool;
    tool.atlas_ref = None;
    with_tool.models.push(tool);
    let d = route_classify(&with_tool, &policy, None);
    assert_eq!(d.route.assigned_tier, AssignedTier::System1);
    assert_eq!(
        d.candidates,
        vec![Candidate::single("priority-rules", "none")]
    );
    let e = evidence(&[]);
    let d = route_classify(&with_tool, &guessed_policy(), Some(&e));
    assert_eq!(
        d.candidates,
        vec![Candidate::single("priority-rules", "none")]
    );

    let generate = routed(route_with_decision_evidence(
        &task_generate(),
        &registry,
        &[],
        &[],
        &policy,
        None,
        now(),
    ));
    assert_eq!(
        generate.stage0[0].reason,
        Some(tier_drop_core::SkipReason::ShapeMismatch)
    );
}

#[test]
fn aggregate_with_null_model_speaks_for_no_model() {
    let e = evidence(&[
        aggregate(|v| v["group"]["identity"]["model"] = Value::Null),
        aggregate(|v| v["group"]["identity"]["model"] = json!("model-atlas:clef-flash@2026-12-01")),
    ]);
    assert_eq!(e.aggregates[0].model_card, None);
    let d = route_classify(&registry_with_jev_card(), &guessed_policy(), Some(&e));
    assert_system_one_left_out(&d);
    let considered = &d.decision_evidence.as_ref().unwrap().considered;
    assert_eq!(considered.len(), 2);
    assert_eq!(considered[0].model_id, None);
    assert!(!considered[0].qualified);
    assert_eq!(considered[0].why_not, vec![NotQualified::NoModelCard]);
    assert_eq!(considered[1].model_id, None);
    assert_eq!(considered[1].why_not, vec![NotQualified::NoRegistryModel]);
    assert!(system_one_detail(&d).contains("jev: no_counting_aggregate"));
}

#[test]
fn policy_v2_reads_with_an_empty_question_map() {
    let mut v = serde_json::to_value(Policy::default()).unwrap();
    v["schema_version"] = json!("tier-drop.policy/2");
    v.as_object_mut().unwrap().remove("freshness");
    v.as_object_mut().unwrap().remove("route");
    let carried = serde_json::from_value::<Policy>(v.clone())
        .unwrap_err()
        .to_string();
    assert!(
        carried.contains("cannot carry decision_evidence"),
        "{carried}"
    );
    v.as_object_mut().unwrap().remove("decision_evidence");
    let p: Policy = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(p.decision_evidence, None);
    let de = p.decision_evidence();
    assert!(de.question_for_family.is_empty());
    assert!(!de.required);
    assert_eq!(de.min_accuracy_lower.as_str(), S1_MIN_ACCURACY_LOWER_GUESS);
    assert_eq!(de.min_coverage.as_str(), S1_MIN_COVERAGE_GUESS);
    assert_eq!(serde_json::to_value(&p).unwrap(), v);
    let e = evidence(&[aggregate(|_| {})]);
    let d = route_classify(&registry_with_jev_card(), &p, Some(&e));
    assert_system_one_left_out(&d);
    assert!(d.decision_evidence.as_ref().unwrap().considered.is_empty());
    assert!(system_one_detail(&d)
        .contains("question_for_family has no entry for family `ticket.priority`"));
    let mut v3 = serde_json::to_value(Policy::default()).unwrap();
    assert_eq!(v3["schema_version"], POLICY_V5);
    v3["schema_version"] = json!(POLICY_V3);
    v3.as_object_mut().unwrap().remove("freshness");
    v3.as_object_mut().unwrap().remove("decision_evidence");
    let missing = serde_json::from_value::<Policy>(v3)
        .unwrap_err()
        .to_string();
    assert!(
        missing.contains("tier-drop.policy/3 policy requires decision_evidence"),
        "{missing}"
    );
    let mut above = serde_json::to_value(Policy::default()).unwrap();
    above["decision_evidence"]["min_coverage"] = json!("1.01");
    assert!(serde_json::from_value::<Policy>(above).is_err());
    let mut float = serde_json::to_value(Policy::default()).unwrap();
    float["decision_evidence"]["min_coverage"] = json!(0.9);
    assert!(serde_json::from_value::<Policy>(float).is_err());
}

#[test]
fn route_record_v1_still_reads() {
    let registry = Registry::example();
    let policy = Policy::default();
    let t = task_classify();
    let d = routed(route(&t, &registry, &[], &[], &policy, now()));
    let rec = RouteRecord::new(
        &t,
        &d,
        RouteInputs::of(&t, &registry, &policy, &[], &[]),
        "2026-12-16T12:00:00Z",
    );
    let v1 = serde_json::to_value(&rec).unwrap();
    assert_eq!(v1["schema_version"], ROUTE_RECORD_V1);
    let back: RouteRecord = serde_json::from_value(v1.clone()).unwrap();
    assert_eq!(back, rec);
    assert_eq!(serde_json::to_value(&back).unwrap(), v1);
    assert_eq!(tier_drop_core::record_sha256(&v1), rec.record_sha256);
    let mut v1_with = v1.clone();
    v1_with["decision_evidence"] = json!([]);
    let e = serde_json::from_value::<RouteRecord>(v1_with)
        .unwrap_err()
        .to_string();
    assert!(e.contains("cannot carry decision_evidence"), "{e}");
    let mut v2_partial = v1.clone();
    v2_partial["schema_version"] = json!(ROUTE_RECORD_V2);
    v2_partial["decision_evidence"] = json!([]);
    let e = serde_json::from_value::<RouteRecord>(v2_partial)
        .unwrap_err()
        .to_string();
    assert!(e.contains("inputs.decision_evidence_sha256"), "{e}");
    let ev = evidence(&[aggregate(|_| {})]);
    let jev = registry_with_jev_card();
    let d2 = route_classify(&jev, &guessed_policy(), Some(&ev));
    let rec2 = RouteRecord::new(
        &t,
        &d2,
        RouteInputs::of(&t, &jev, &guessed_policy(), &[], &[]),
        "2026-12-16T12:00:00Z",
    );
    let v2 = serde_json::to_value(&rec2).unwrap();
    assert_eq!(
        serde_json::from_value::<RouteRecord>(v2.clone()).unwrap(),
        rec2
    );
    assert_ne!(rec2.inputs_sha256, rec.inputs_sha256);
    let mut inconsistent = rec2.clone();
    inconsistent.decision_evidence.as_mut().unwrap()[0].qualified = false;
    assert_eq!(
        validate_route_record(&inconsistent)
            .iter()
            .map(|i| i.code.as_str())
            .collect::<Vec<_>>(),
        vec!["decision_evidence_entry_inconsistent"]
    );
}

#[test]
fn route_record_tailored_after_system_1_still_needs_its_exclusion() {
    let t = task_invoice();
    let registry = Registry::example();
    let policy = Policy {
        tailored_first: false,
        ..Policy::default()
    };
    let dq = Disqualification {
        schema_version: DISQUALIFICATION_SCHEMA_VERSION.to_string(),
        disqualification_id: "dq-specialised0000".into(),
        family: t.family.clone(),
        tier: Tier::Specialised,
        reason: DisqualificationReason::Operator,
        evidence: vec!["a-evidence".into()],
        detail: "test".into(),
        registry_as_of: "2026-10-19".into(),
        decided_at: "2026-10-19T09:00:00Z".into(),
        expires_at: None,
        held_out: None,
        record_sha256: String::new(),
    };
    let dqs = [dq];
    let d = routed(route(&t, &registry, &dqs, &[], &policy, now()));
    let tiers: Vec<(Tier, Stage0Status)> = d.stage0.iter().map(|e| (e.tier, e.status)).collect();
    assert_eq!(
        tiers,
        vec![
            (Tier::SystemOne, Stage0Status::Excluded),
            (Tier::Specialised, Stage0Status::Excluded),
            (Tier::Tailored, Stage0Status::Open),
        ]
    );
    assert_eq!(d.engine_tier, Some(Tier::Tailored));
    let mut rec = RouteRecord::new(
        &t,
        &d,
        RouteInputs::of(&t, &registry, &policy, &dqs, &[]),
        "2026-12-16T12:00:00Z",
    );
    assert!(validate_route_record(&rec).is_empty());
    rec.route.tier_drop_proof.system_1_exclusion = None;
    assert_eq!(
        validate_route_record(&rec)
            .iter()
            .map(|i| i.code.as_str())
            .collect::<Vec<_>>(),
        vec!["system_1_exclusion_missing"]
    );
}

fn now() -> tier_drop_core::UtcInstant {
    tier_drop_core::UtcInstant::parse("2026-12-16T12:00:00Z").expect("a fixed UTC instant")
}

fn operator_dq(family: &str, tier: Tier) -> Disqualification {
    Disqualification {
        schema_version: DISQUALIFICATION_SCHEMA_VERSION.to_string(),
        disqualification_id: format!("dq-{}", tier.as_str()),
        family: family.to_string(),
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

#[test]
fn evidence_excluded_system_one_with_every_later_tier_disqualified_gives_no_route() {
    let t = task_classify();
    let registry = registry_with_jev_card();
    let policy = guessed_policy();
    let later = [
        Tier::Specialised,
        Tier::CheapGeneralist,
        Tier::Frontier,
        Tier::Tailored,
    ];
    let dqs: Vec<Disqualification> = later
        .iter()
        .map(|tier| operator_dq(FAMILY, *tier))
        .collect();
    let e = evidence(&[aggregate(|v| v["coverage"] = json!("0.5"))]);
    let refusal = |outcome: RouteOutcome| match outcome {
        RouteOutcome::Refused { issues, .. } => issues,
        RouteOutcome::Routed(d) => panic!("expected ladder_exhausted, got {:?}", d.route),
    };
    let with_evidence = refusal(route_with_decision_evidence(
        &t,
        &registry,
        &dqs,
        &[],
        &policy,
        Some(&e),
        now(),
    ));
    assert_eq!(with_evidence.len(), 1, "{with_evidence:?}");
    assert_eq!(with_evidence[0].code, "ladder_exhausted");
    assert!(
        with_evidence[0]
            .message
            .contains("system_one: decision_evidence_not_qualified: "),
        "{}",
        with_evidence[0].message
    );
    let mut every = dqs.clone();
    every.push(operator_dq(FAMILY, Tier::SystemOne));
    let disqualified = refusal(route(&t, &registry, &every, &[], &policy, now()));
    assert_eq!(disqualified[0].code, "ladder_exhausted");
    let without = routed(route(&t, &registry, &dqs, &[], &policy, now()));
    assert_eq!(without.route.assigned_tier, AssignedTier::System1);
    assert_eq!(without.engine_tier, Some(Tier::SystemOne));
}
