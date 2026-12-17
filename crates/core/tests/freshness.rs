use serde_json::{json, Value};
use tier_drop_core::freshness::{assess, is_stale, Quarantine};
use tier_drop_core::route::{
    route, route_with_evidence, RouteDecision, RouteEvidence, RouteInputs, RouteOutcome,
    RouteRecord, ROUTE_RECORD_V1, ROUTE_RECORD_V2, ROUTE_RECORD_V3,
};
use tier_drop_core::utc::utc_day;
use tier_drop_core::{
    adjacent, decide, plan_next, AdjacentMoves, Attempt, Disqualification, DisqualificationReason,
    FreshnessPolicy, Issue, ModelRef, Plan, Policy, QuarantineReason, Registry, RouteFact,
    RouteFacts, RoutingDecision, Task, Tier, UnknownReason, UtcInstant,
    DISQUALIFICATION_SCHEMA_VERSION,
};

const FIXTURE_JSON: &str = include_str!("fixtures/registry-v3.json");
const JEV_ROUTE: &str = "route.omlx-mini.mini-jev";
const LAYA_ROUTE: &str = "route.omlx-mini.mini-laya";

fn instant(text: &str) -> UtcInstant {
    UtcInstant::parse(text).unwrap()
}

fn now() -> UtcInstant {
    instant("2026-12-16T12:00:00Z")
}

fn registry() -> Registry {
    let mut v: Value = serde_json::from_str(FIXTURE_JSON).unwrap();
    for m in v["models"].as_array_mut().unwrap() {
        let route = match m["id"].as_str() {
            Some("jev") => JEV_ROUTE,
            Some("laya") => LAYA_ROUTE,
            _ => continue,
        };
        m["atlas_route"] = json!(format!("model-atlas:{route}@2026.12.16-2"));
    }
    serde_json::from_value(v).unwrap()
}

fn fact(model_id: &str, route_id: &str, last_verified: &str, freshness_days: u32) -> RouteFact {
    RouteFact {
        model_id: model_id.to_string(),
        route_id: route_id.to_string(),
        last_verified: last_verified.to_string(),
        freshness_days,
    }
}

fn facts_with_stale_jev() -> RouteFacts {
    RouteFacts {
        routes: vec![
            fact("jev", JEV_ROUTE, "2026-11-17", 7),
            fact("laya", LAYA_ROUTE, "2026-12-16", 7),
        ],
        quarantined: Vec::new(),
    }
}

fn task_classify() -> Task {
    serde_json::from_value(json!({
        "schema_version": "tier-drop.task/1",
        "task_id": "t-classify",
        "family": "ticket.priority",
        "shape": "classify",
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

fn reject_stale() -> Policy {
    Policy {
        freshness: Some(FreshnessPolicy { reject_stale: true }),
        ..Policy::default()
    }
}

fn routed(outcome: RouteOutcome) -> RouteDecision {
    match outcome {
        RouteOutcome::Routed(d) => *d,
        RouteOutcome::Refused { issues, .. } => panic!("expected a route, got {issues:?}"),
    }
}

fn refused(outcome: RouteOutcome) -> Vec<Issue> {
    match outcome {
        RouteOutcome::Refused { issues, .. } => issues,
        RouteOutcome::Routed(d) => panic!("expected a refusal, got {:?}", d.route),
    }
}

fn with_routes(facts: &RouteFacts) -> RouteEvidence<'_> {
    RouteEvidence {
        decision_evidence: None,
        routes: Some(facts),
    }
}

type PlanNextEntry =
    fn(&Task, &Registry, &[Disqualification], &[Attempt], &Policy, UtcInstant) -> Plan;
type AdjacentEntry =
    fn(&ModelRef, &Task, &Registry, &[Disqualification], &Policy, UtcInstant) -> AdjacentMoves;
type DecideEntry = fn(
    &Task,
    &Registry,
    &[Disqualification],
    &[Attempt],
    &Policy,
    Option<&RouteFacts>,
    UtcInstant,
) -> Result<RoutingDecision, Vec<Issue>>;
type RouteEntry =
    fn(&Task, &Registry, &[Disqualification], &[Attempt], &Policy, UtcInstant) -> RouteOutcome;
type RouteWithEvidenceEntry = fn(
    &Task,
    &Registry,
    &[Disqualification],
    &[Attempt],
    &Policy,
    RouteEvidence<'_>,
    UtcInstant,
) -> RouteOutcome;

#[test]
fn entry_points_require_now() {
    let _: PlanNextEntry = plan_next;
    let _: AdjacentEntry = adjacent;
    let _: DecideEntry = decide;
    let _: RouteEntry = route;
    let _: RouteWithEvidenceEntry = route_with_evidence;
}

#[test]
fn non_utc_offset_is_refused() {
    assert_eq!(
        instant("2026-12-16T12:00:00Z").to_string(),
        "2026-12-16T12:00:00Z"
    );
    for text in [
        "2026-12-16T12:00:00+00:00",
        "2026-12-16T12:00:00-00:00",
        "2026-12-16T05:00:00-07:00",
        "2026-12-16T12:00:00+0000",
        "2026-12-16T12:00:00",
        "2026-12-16T12:00:00z",
        "2026-12-16T12:00:00.5+01:00",
    ] {
        let refusal = UtcInstant::parse(text).unwrap_err();
        assert!(refusal.contains(text), "{refusal}");
    }
    let offset = UtcInstant::parse("2026-12-16T12:00:00+00:00").unwrap_err();
    assert!(offset.contains("`+00:00` is a UTC offset"), "{offset}");
}

#[test]
fn boundary_day_is_fresh() {
    let r = registry();
    let facts = RouteFacts {
        routes: vec![
            fact("jev", JEV_ROUTE, "2026-12-09", 7),
            fact("laya", LAYA_ROUTE, "2026-12-16", 7),
        ],
        quarantined: Vec::new(),
    };
    let last = utc_day("2026-12-09").unwrap();
    assert!(!is_stale(last, 7, instant("2026-12-16T23:59:59Z")));
    assert!(is_stale(last, 7, instant("2026-12-17T00:00:00Z")));
    let fresh = assess(
        &r,
        &facts,
        &Policy::default(),
        instant("2026-12-16T23:59:59Z"),
    )
    .unwrap();
    assert!(fresh.stale.is_empty(), "{fresh:?}");
    let stale = assess(
        &r,
        &facts,
        &Policy::default(),
        instant("2026-12-17T00:00:00Z"),
    )
    .unwrap();
    assert_eq!(stale.stale.len(), 1, "{stale:?}");
    assert_eq!(stale.stale[0].model_id, "jev");
    assert_eq!(stale.stale[0].route_id, JEV_ROUTE);
    assert_eq!(stale.stale[0].age_days, 8);
    assert_eq!(stale.now, "2026-12-17T00:00:00Z");
}

#[test]
fn stale_fact_is_listed_not_refused_by_default() {
    let r = registry();
    let t = task_classify();
    let facts = facts_with_stale_jev();
    let policy = Policy::default();
    assert!(!policy.freshness().reject_stale);
    let d = routed(route_with_evidence(
        &t,
        &r,
        &[],
        &[],
        &policy,
        with_routes(&facts),
        now(),
    ));
    let listed = d.freshness.clone().unwrap();
    assert_eq!(
        listed
            .stale
            .iter()
            .map(|s| (s.model_id.as_str(), s.route_id.as_str(), s.age_days))
            .collect::<Vec<_>>(),
        vec![("jev", JEV_ROUTE, 29)]
    );
    assert!(listed
        .unknown
        .iter()
        .any(|u| u.model_id == "deepseek-4.1-flash"
            && u.route_id.is_none()
            && u.reason == UnknownReason::NoAtlasRoute));
    assert!(!listed
        .unknown
        .iter()
        .any(|u| u.model_id == "jev" || u.model_id == "laya" || u.model_id == "codemod-tool"));
    let record = RouteRecord::new(&t, &d, RouteInputs::of(&t, &r, &policy, &[], &[]), "x");
    assert_eq!(record.schema_version, ROUTE_RECORD_V3);
    let written = serde_json::to_value(&record).unwrap();
    assert_eq!(written["freshness"]["stale"][0]["model_id"], "jev");
    assert_eq!(written["freshness"]["stale"][0]["route_id"], JEV_ROUTE);
    assert_eq!(written["freshness"]["now"], "2026-12-16T12:00:00Z");
    let reread: RouteRecord = serde_json::from_value(written).unwrap();
    assert_eq!(reread, record);
    let decision = decide(&t, &r, &[], &[], &policy, Some(&facts), now()).unwrap();
    assert_eq!(decision.schema_version, "tier-drop.routing_decision/4");
    let listed = decision.freshness.as_ref().unwrap();
    assert_eq!(listed.stale[0].model_id, "jev");
    assert_eq!(listed.stale[0].route_id, JEV_ROUTE);
    let written = serde_json::to_value(&decision).unwrap();
    assert_eq!(
        serde_json::from_value::<RoutingDecision>(written).unwrap(),
        decision
    );
    let plain = decide(&t, &r, &[], &[], &policy, None, now()).unwrap();
    assert_eq!(plain.schema_version, "tier-drop.routing_decision/3");
    assert_eq!(plain.freshness, None);
}

#[test]
fn stale_fact_is_refused_when_reject_stale() {
    let r = registry();
    let t = task_classify();
    let facts = facts_with_stale_jev();
    let policy = reject_stale();
    let issues = refused(route_with_evidence(
        &t,
        &r,
        &[],
        &[],
        &policy,
        with_routes(&facts),
        now(),
    ));
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "route_stale");
    for part in [
        "`jev`",
        JEV_ROUTE,
        "2026-11-17",
        "29 days",
        "freshness_days is 7",
    ] {
        assert!(issues[0].message.contains(part), "{}", issues[0].message);
    }
    let refused_decision = decide(&t, &r, &[], &[], &policy, Some(&facts), now()).unwrap_err();
    assert_eq!(refused_decision, issues);
    let fresh = RouteFacts {
        routes: vec![
            fact("jev", JEV_ROUTE, "2026-12-15", 7),
            fact("laya", LAYA_ROUTE, "2026-12-16", 7),
        ],
        quarantined: Vec::new(),
    };
    let d = routed(route_with_evidence(
        &t,
        &r,
        &[],
        &[],
        &policy,
        with_routes(&fresh),
        now(),
    ));
    assert!(d.freshness.unwrap().stale.is_empty());
}

#[test]
fn quarantined_routes_are_listed_with_their_models_and_reasons() {
    let r = registry();
    let facts = RouteFacts {
        routes: facts_with_stale_jev().routes,
        quarantined: vec![
            Quarantine {
                route_key: "k-laya".into(),
                provider_id: "omlx-mini".into(),
                wire_id: "mini-laya".into(),
                question_id: "q".into(),
                route_id: Some(LAYA_ROUTE.into()),
                reason: QuarantineReason::Drift,
            },
            Quarantine {
                route_key: "k-elsewhere".into(),
                provider_id: "omlx-mbp-test".into(),
                wire_id: "clef-flash".into(),
                question_id: "q".into(),
                route_id: None,
                reason: QuarantineReason::NeverQualified,
            },
        ],
    };
    let listed = assess(&r, &facts, &reject_stale_off(), now()).unwrap();
    assert_eq!(listed.quarantined.len(), 2);
    assert_eq!(listed.quarantined[0].model_ids, vec!["laya".to_string()]);
    assert_eq!(listed.quarantined[0].reason, QuarantineReason::Drift);
    assert!(listed.quarantined[1].model_ids.is_empty());
    assert_eq!(listed.quarantined[1].route_id, None);
}

fn reject_stale_off() -> Policy {
    Policy::default()
}

fn dq(family: &str, registry_as_of: &str) -> Disqualification {
    Disqualification {
        schema_version: DISQUALIFICATION_SCHEMA_VERSION.to_string(),
        disqualification_id: "dq-misbound00000".into(),
        family: family.into(),
        tier: Tier::SystemOne,
        reason: DisqualificationReason::Operator,
        evidence: vec!["a-1".into()],
        detail: "test".into(),
        registry_as_of: registry_as_of.into(),
        decided_at: "2026-10-19T09:00:00Z".into(),
        expires_at: None,
        held_out: None,
        record_sha256: String::new(),
    }
}

#[test]
fn misbound_disqualification_is_refused() {
    let r = Registry::example();
    let t = task_classify();
    let other_family = dq("other.family", "2026-10-19");
    let issues = other_family.binding_issues(&t, &r);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "disqualification_misbound");
    assert!(issues[0].message.contains("`other.family`"));
    assert!(issues[0].message.contains("`ticket.priority`"));
    let newer = dq("ticket.priority", "2026-11-01");
    let issues = newer.binding_issues(&t, &r);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].message.contains("`2026-11-01`"));
    assert!(issues[0].message.contains("`2026-10-19`"));
    let refusal = refused(route(
        &t,
        &r,
        std::slice::from_ref(&newer),
        &[],
        &Policy::default(),
        now(),
    ));
    assert_eq!(refusal, issues);
    assert_eq!(
        decide(
            &t,
            &r,
            std::slice::from_ref(&newer),
            &[],
            &Policy::default(),
            None,
            now()
        )
        .unwrap_err(),
        issues
    );
    let bound = dq("ticket.priority", "2026-10-19");
    assert!(bound.binding_issues(&t, &r).is_empty());
    let older = dq("ticket.priority", "2026-09-01");
    let d = routed(route(
        &t,
        &r,
        &[older, other_family],
        &[],
        &Policy::default(),
        now(),
    ));
    assert_eq!(d.engine_tier, Some(Tier::SystemOne));
}

#[test]
fn older_route_records_still_read() {
    let t = task_classify();
    let r = registry();
    let policy = Policy::default();
    let plain = routed(route(&t, &r, &[], &[], &policy, now()));
    let v1 = RouteRecord::new(&t, &plain, RouteInputs::of(&t, &r, &policy, &[], &[]), "x");
    assert_eq!(v1.schema_version, ROUTE_RECORD_V1);
    let v1_text = serde_json::to_string(&v1).unwrap();
    assert!(!v1_text.contains("freshness"), "{v1_text}");
    let mut v2_value = serde_json::to_value(&v1).unwrap();
    v2_value["schema_version"] = json!(ROUTE_RECORD_V2);
    v2_value["decision_evidence"] = json!([]);
    v2_value["inputs"]["decision_evidence_sha256"] = Value::Null;
    for value in [serde_json::to_value(&v1).unwrap(), v2_value.clone()] {
        let reread: RouteRecord = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&reread).unwrap(), value);
    }
    let facts = facts_with_stale_jev();
    let v3 = RouteRecord::new(
        &t,
        &routed(route_with_evidence(
            &t,
            &r,
            &[],
            &[],
            &policy,
            with_routes(&facts),
            now(),
        )),
        RouteInputs::of(&t, &r, &policy, &[], &[]),
        "x",
    );
    let v3_value = serde_json::to_value(&v3).unwrap();
    let mut v1_with_freshness = serde_json::to_value(&v1).unwrap();
    v1_with_freshness["freshness"] = v3_value["freshness"].clone();
    let refusal = serde_json::from_value::<RouteRecord>(v1_with_freshness)
        .unwrap_err()
        .to_string();
    assert!(refusal.contains(ROUTE_RECORD_V3), "{refusal}");
    let mut v2_with_freshness = v2_value;
    v2_with_freshness["freshness"] = v3_value["freshness"].clone();
    assert!(serde_json::from_value::<RouteRecord>(v2_with_freshness).is_err());
    let mut v3_without = v3_value.clone();
    v3_without.as_object_mut().unwrap().remove("freshness");
    assert!(serde_json::from_value::<RouteRecord>(v3_without).is_err());
    let mut newer = v3_value;
    newer["schema_version"] = json!("tier-drop.route_record/4");
    let refusal = serde_json::from_value::<RouteRecord>(newer)
        .unwrap_err()
        .to_string();
    assert!(refusal.contains(ROUTE_RECORD_V3), "{refusal}");
}
