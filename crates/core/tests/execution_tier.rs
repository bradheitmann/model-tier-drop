use serde_json::{json, Value};
use tier_drop_core::registry::REGISTRY_EXAMPLE_JSON;
use tier_drop_core::{
    adjacent, decide, plan_next, qos_gate, validate_registry, Attempt, Candidate, ExecutionTier,
    ModelKind, ModelRef, MoveKind, Plan, Policy, Registry, SkipReason, Task, Tier,
};

const FIXTURE_JSON: &str = include_str!("fixtures/registry-v3.json");

const TIER_NAMES: [&str; 5] = [
    "system_one",
    "specialised",
    "cheap_generalist",
    "frontier",
    "tailored",
];

const EXECUTION_TIER_NAMES: [&str; 6] = [
    "system-1",
    "specialized-slm",
    "flash",
    "core",
    "frontier",
    "frontier-elite",
];

const SHAPE_MISMATCH_DETAIL: &str =
    "task shape `code` is not a decision shape (classify, choose, route, yes_no)";

fn fixture_value() -> Value {
    serde_json::from_str(FIXTURE_JSON).unwrap()
}

fn fixture() -> Registry {
    serde_json::from_str(FIXTURE_JSON).unwrap()
}

fn registry_of(v: Value) -> Registry {
    serde_json::from_value(v).unwrap()
}

fn codes(r: &Registry) -> Vec<String> {
    validate_registry(r).into_iter().map(|i| i.code).collect()
}

fn model_index(v: &Value, id: &str) -> usize {
    v["models"]
        .as_array()
        .unwrap()
        .iter()
        .position(|m| m["id"] == id)
        .unwrap()
}

fn first_model_of_tier(v: &Value, tier: &str) -> usize {
    v["models"]
        .as_array()
        .unwrap()
        .iter()
        .position(|m| m["tier"] == tier)
        .unwrap()
}

fn example_value() -> Value {
    serde_json::from_str(REGISTRY_EXAMPLE_JSON).unwrap()
}

fn relabel_without_v3_fields(mut v: Value, version: &str) -> Value {
    v["schema_version"] = json!(version);
    for m in v["models"].as_array_mut().unwrap() {
        let m = m.as_object_mut().unwrap();
        m.remove("execution_tier");
        m.remove("kind");
        if version == "tier-drop.registry/1" {
            m.remove("lineage");
            m.remove("atlas_ref");
        }
    }
    v
}

fn task(id: &str, family: &str, shape: &str) -> Task {
    serde_json::from_value(json!({
        "task_id": id, "family": family, "shape": shape,
        "input_sha256": "0".repeat(64),
        "rights": { "process": true, "train": true, "send_remote": true, "export": true },
        "floors": [
            { "metric": "quality", "min": 0.9 },
            { "metric": "accuracy", "min": 0.9 },
            { "metric": "completeness", "min": 0.9 }
        ],
        "qos": { "availability_min": 0.9, "p95_latency_max_ms": 10000, "error_rate_max": 0.1 },
        "review": "strict",
        "created_at": "2026-10-19T10:00:00Z"
    }))
    .unwrap()
}

fn generate_task() -> Task {
    task("t-generate", "release_notes.draft", "generate")
}

fn code_task() -> Task {
    task("t-code", "code.fix", "code")
}

fn attempt(task: &Task, id: &str, tier: &str, model: &str, level: &str) -> Attempt {
    serde_json::from_value(json!({
        "attempt_id": id, "task_id": task.task_id, "family": task.family,
        "tier": tier,
        "candidate": { "kind": "single", "model_id": model, "reasoning_level": level },
        "outcome": "answered",
        "metrics": { "quality": 0.95, "accuracy": 0.95, "completeness": 0.95 },
        "judge": { "kind": "deterministic", "ref": "exact-match" },
        "cost_micro_usd": 1000,
        "latency_ms": 500, "tokens": { "input": 100, "output": 20 },
        "input_sha256": "0".repeat(64), "output_sha256": null,
        "rights": { "process": true, "train": true, "send_remote": true, "export": true },
        "eval_item_id": null, "recorded_at": "2026-10-19T11:00:00Z"
    }))
    .unwrap()
}

fn with_jev_copy_of_any_shape(mut v: Value) -> Value {
    let mut copy = v["models"][model_index(&v, "jev")].clone();
    copy["id"] = json!("jev-any-shape");
    copy["shapes"] = json!([]);
    v["models"].as_array_mut().unwrap().push(copy);
    v
}

fn without_model(mut v: Value, id: &str) -> Value {
    v["models"]
        .as_array_mut()
        .unwrap()
        .retain(|m| m["id"] != id);
    v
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

fn frontier_models_by_cost(r: &Registry) -> Vec<(u64, String, bool)> {
    let mut v: Vec<(u64, String, bool)> = r
        .models
        .iter()
        .filter(|m| m.tier == Tier::Frontier)
        .map(|m| {
            (
                m.cost_key().expect("every frontier model is priced"),
                m.id.clone(),
                m.is_frontier_elite(),
            )
        })
        .collect();
    v.sort();
    v
}

#[test]
fn registry_v3_accepts_execution_tier_and_kind() {
    let r = fixture();
    assert_eq!(r.schema_version, "tier-drop.registry/3");
    assert_eq!(validate_registry(&r), vec![]);
    let tool = r.model("codemod-tool").unwrap();
    assert_eq!(tool.kind, ModelKind::DeterministicTool);
    assert_eq!(tool.tier, Tier::SystemOne);
    let tier_of = |id: &str| r.model(id).unwrap().execution_tier;
    for id in ["glm-5.3", "mistral-4", "kimi-k3", "qwen-3.8-max"] {
        assert_eq!(tier_of(id), Some(ExecutionTier::Core), "{id}");
    }
    for id in ["opus-5.5", "gpt-6.1-sol"] {
        assert_eq!(tier_of(id), Some(ExecutionTier::Frontier), "{id}");
    }
    assert_eq!(tier_of("elite-open-1"), Some(ExecutionTier::FrontierElite));
    assert_eq!(serde_json::to_value(&r).unwrap(), fixture_value());
}

#[test]
fn execution_tier_names_are_the_prompts_strings_and_unknown_values_are_refused() {
    let names: Vec<&str> = ExecutionTier::ALL.iter().map(|e| e.as_str()).collect();
    assert_eq!(names, EXECUTION_TIER_NAMES.to_vec());
    for (e, name) in ExecutionTier::ALL.iter().zip(EXECUTION_TIER_NAMES) {
        assert_eq!(serde_json::to_value(e).unwrap(), json!(name));
        assert_eq!(
            serde_json::from_value::<ExecutionTier>(json!(name)).unwrap(),
            *e
        );
    }
    assert_eq!(
        serde_json::to_value(ModelKind::DeterministicTool).unwrap(),
        json!("deterministic_tool")
    );
    assert_eq!(
        serde_json::to_value(ModelKind::Model).unwrap(),
        json!("model")
    );
    let mut v = fixture_value();
    let i = model_index(&v, "glm-5.3");
    v["models"][i]["execution_tier"] = json!("ultra");
    assert!(serde_json::from_value::<Registry>(v).is_err());
    let mut v = fixture_value();
    let i = model_index(&v, "jev");
    v["models"][i]["kind"] = json!("script");
    assert!(serde_json::from_value::<Registry>(v).is_err());
}

#[test]
fn absent_v3_fields_are_not_written_back() {
    let example = Registry::example();
    let v = serde_json::to_value(&example).unwrap();
    for m in v["models"].as_array().unwrap() {
        assert!(m.get("execution_tier").is_none(), "{m}");
        assert!(m.get("kind").is_none(), "{m}");
    }
    assert_eq!(v, example_value());
}

#[test]
fn execution_tier_on_v2_is_refused_naming_v3() {
    for version in ["tier-drop.registry/1", "tier-drop.registry/2"] {
        let mut v = relabel_without_v3_fields(example_value(), version);
        let i = model_index(&v, "deepseek-4.1-flash");
        v["models"][i]["execution_tier"] = json!("flash");
        let r = registry_of(v);
        let issues = validate_registry(&r);
        assert_eq!(issues.len(), 1, "{version}: {issues:?}");
        assert_eq!(issues[0].code, "execution_tier_requires_registry_v3");
        assert!(
            issues[0].message.contains("tier-drop.registry/3"),
            "{}",
            issues[0].message
        );
        assert!(issues[0].message.contains(version), "{}", issues[0].message);
    }
}

#[test]
fn kind_on_v2_is_refused_naming_v3() {
    for version in ["tier-drop.registry/1", "tier-drop.registry/2"] {
        let mut v = relabel_without_v3_fields(example_value(), version);
        let i = model_index(&v, "jev");
        v["models"][i]["kind"] = json!("deterministic_tool");
        let r = registry_of(v);
        let issues = validate_registry(&r);
        assert_eq!(issues.len(), 1, "{version}: {issues:?}");
        assert_eq!(issues[0].code, "kind_requires_registry_v3");
        assert!(
            issues[0].message.contains("tier-drop.registry/3"),
            "{}",
            issues[0].message
        );
    }
}

#[test]
fn registry_v4_is_refused_listing_accepted_versions() {
    let mut v = fixture_value();
    v["schema_version"] = json!("tier-drop.registry/4");
    let r = registry_of(v);
    let issues = validate_registry(&r);
    assert_eq!(codes(&r), vec!["unsupported_schema_version".to_string()]);
    for accepted in [
        "tier-drop.registry/1",
        "tier-drop.registry/2",
        "tier-drop.registry/3",
    ] {
        assert!(
            issues[0].message.contains(accepted),
            "{}",
            issues[0].message
        );
    }
    assert!(
        issues[0].message.contains("tier-drop.registry/4"),
        "{}",
        issues[0].message
    );
}

fn written_table_allows(tier: &str, execution_tier: &str) -> bool {
    matches!(
        (tier, execution_tier),
        ("system_one", "system-1")
            | ("specialised", "specialized-slm")
            | ("tailored", "specialized-slm")
            | ("cheap_generalist", "flash")
            | ("frontier", "core")
            | ("frontier", "frontier")
            | ("frontier", "frontier-elite")
    )
}

#[test]
fn execution_tier_incompatible_is_refused_for_every_disallowed_pair() {
    let mut pairs = 0;
    let mut disallowed = 0;
    for tier in TIER_NAMES {
        for execution_tier in EXECUTION_TIER_NAMES {
            pairs += 1;
            let mut v = fixture_value();
            let i = first_model_of_tier(&v, tier);
            let id = v["models"][i]["id"].as_str().unwrap().to_string();
            v["models"][i]["execution_tier"] = json!(execution_tier);
            let r = registry_of(v);
            let issues = validate_registry(&r);
            let tier_value: Tier = serde_json::from_value(json!(tier)).unwrap();
            let execution_value: ExecutionTier =
                serde_json::from_value(json!(execution_tier)).unwrap();
            let allowed = written_table_allows(tier, execution_tier);
            assert_eq!(
                ExecutionTier::allowed_for(tier_value).contains(&execution_value),
                allowed,
                "allowed_for({tier}) and `{execution_tier}`"
            );
            if allowed {
                assert_eq!(issues, vec![], "{tier} with {execution_tier}");
            } else {
                disallowed += 1;
                assert_eq!(issues.len(), 1, "{tier} with {execution_tier}: {issues:?}");
                assert_eq!(issues[0].code, "execution_tier_incompatible");
                assert!(issues[0].message.contains(&id), "{}", issues[0].message);
                assert!(
                    issues[0].message.contains(execution_tier),
                    "{}",
                    issues[0].message
                );
            }
        }
    }
    assert_eq!(pairs, 30);
    assert_eq!(disallowed, 30 - 7);
}

#[test]
fn an_absent_execution_tier_takes_the_first_allowed_value() {
    let default_of = |tier: &str| match tier {
        "system_one" => ExecutionTier::System1,
        "specialised" | "tailored" => ExecutionTier::SpecializedSlm,
        "cheap_generalist" => ExecutionTier::Flash,
        "frontier" => ExecutionTier::Frontier,
        other => panic!("unknown tier {other}"),
    };
    for tier in TIER_NAMES {
        let value: Tier = serde_json::from_value(json!(tier)).unwrap();
        assert_eq!(
            ExecutionTier::default_for(value),
            default_of(tier),
            "{tier}"
        );
        assert_eq!(
            ExecutionTier::allowed_for(value).first().copied(),
            Some(default_of(tier)),
            "{tier}"
        );
    }
    for m in &Registry::example().models {
        assert_eq!(m.execution_tier, None);
        assert_eq!(
            m.effective_execution_tier(),
            ExecutionTier::default_for(m.tier),
            "{}",
            m.id
        );
    }
}

#[test]
fn v2_registry_has_no_core_or_elite_model() {
    let mut registries = vec![Registry::example()];
    registries.push(registry_of(relabel_without_v3_fields(
        without_model(fixture_value(), "codemod-tool"),
        "tier-drop.registry/2",
    )));
    for r in &registries {
        assert_eq!(validate_registry(r), vec![]);
        assert!(r
            .models
            .iter()
            .any(|m| m.effective_execution_tier() == ExecutionTier::Frontier));
        for m in &r.models {
            let effective = m.effective_execution_tier();
            assert_ne!(effective, ExecutionTier::Core, "{}", m.id);
            assert_ne!(effective, ExecutionTier::FrontierElite, "{}", m.id);
            assert!(!m.is_frontier_elite(), "{}", m.id);
        }
    }
}

#[test]
fn deterministic_tool_outside_system_one_is_refused() {
    let mut v = fixture_value();
    let i = model_index(&v, "deepseek-4.1-flash");
    v["models"][i]["kind"] = json!("deterministic_tool");
    v["models"][i]["shapes"] = json!(["code"]);
    v["models"][i]["reasoning_levels"] = json!(["none"]);
    let r = registry_of(v);
    let issues = validate_registry(&r);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "deterministic_tool_outside_system_one");
    assert!(
        issues[0].message.contains("deepseek-4.1-flash"),
        "{}",
        issues[0].message
    );
}

#[test]
fn deterministic_tool_without_shapes_is_refused() {
    let mut v = fixture_value();
    let i = model_index(&v, "codemod-tool");
    v["models"][i]["shapes"] = json!([]);
    let r = registry_of(v);
    let issues = validate_registry(&r);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].code, "deterministic_tool_without_shapes");
    assert!(
        issues[0].message.contains("codemod-tool"),
        "{}",
        issues[0].message
    );
}

#[test]
fn deterministic_tool_reasoning_levels_must_be_exactly_none() {
    for levels in [
        json!(["none", "thinking"]),
        json!(["thinking"]),
        json!(["low"]),
    ] {
        let mut v = fixture_value();
        let i = model_index(&v, "codemod-tool");
        v["models"][i]["reasoning_levels"] = levels.clone();
        let r = registry_of(v);
        let issues = validate_registry(&r);
        assert_eq!(issues.len(), 1, "{levels}: {issues:?}");
        assert_eq!(issues[0].code, "deterministic_tool_reasoning_levels");
        assert!(
            issues[0].message.contains("codemod-tool"),
            "{}",
            issues[0].message
        );
    }
}

#[test]
fn a_tool_may_list_non_decision_shapes_and_a_decision_model_may_not() {
    let r = fixture();
    assert_eq!(validate_registry(&r), vec![]);
    let mut v = fixture_value();
    let i = model_index(&v, "jev");
    v["models"][i]["shapes"] = json!(["classify", "code"]);
    assert_eq!(
        codes(&registry_of(v)),
        vec!["tier1_non_decision_shape".to_string()]
    );
}

fn assert_elite_premises(r: &Registry, task: &Task) {
    let elite = r.model("elite-open-1").unwrap();
    assert!(elite.open_weight);
    assert!(elite.is_frontier_elite());
    assert_eq!(elite.tier, Tier::Frontier);
    assert!(elite.fits(task));
    let gate = qos_gate(r, task, &Policy::default());
    assert!(gate.is_qualified("elite-open-1"));
    let by_cost = frontier_models_by_cost(r);
    assert_eq!(by_cost[0].1, "elite-open-1", "{by_cost:?}");
    assert!(by_cost[0].0 < by_cost[1].0, "{by_cost:?}");
    for (_, id, _) in &by_cost {
        assert!(gate.is_qualified(id), "{id}");
    }
}

#[test]
fn frontier_elite_is_never_offered_by_plan_next_or_adjacent() {
    let task = generate_task();
    let policy = Policy::default();
    let r = fixture();
    assert_elite_premises(&r, &task);

    let mut v = fixture_value();
    v["models"]
        .as_array_mut()
        .unwrap()
        .retain(|m| m["tier"] != "cheap_generalist");
    let at_frontier = registry_of(v);
    assert_elite_premises(&at_frontier, &task);
    match plan_next(&task, &at_frontier, &[], &[], &policy, now()) {
        Plan::Try {
            tier, candidates, ..
        } => {
            assert_eq!(tier, Tier::Frontier);
            let ids = single_ids(&candidates);
            assert!(!ids.is_empty());
            assert!(!ids.iter().any(|id| id == "elite-open-1"), "{ids:?}");
            for id in [
                "glm-5.3",
                "mistral-4",
                "kimi-k3",
                "qwen-3.8-max",
                "opus-5.5",
            ] {
                assert!(ids.iter().any(|x| x == id), "{id} missing from {ids:?}");
            }
        }
        other => panic!("expected a frontier try plan, got {other:?}"),
    }

    let from = ModelRef {
        model_id: "deepseek-4.1-flash".to_string(),
        reasoning_level: "none".to_string(),
    };
    let moves = adjacent(&from, &task, &r, &[], &policy, now());
    assert_eq!(moves.issues, vec![]);
    let up: Vec<&str> = moves
        .moves
        .iter()
        .filter(|m| m.kind == MoveKind::OneTierUp)
        .map(|m| m.to.model_id.as_str())
        .collect();
    assert!(!up.is_empty());
    assert!(!up.contains(&"elite-open-1"), "{up:?}");
    assert!(up.contains(&"mistral-4"), "{up:?}");
    assert!(moves.moves.iter().all(|m| m.to.model_id != "elite-open-1"));
}

#[test]
fn frontier_elite_is_never_a_composition_helper() {
    let task = generate_task();
    let policy = Policy::default();
    let r = fixture();
    assert_elite_premises(&r, &task);
    let expected = frontier_models_by_cost(&r)
        .into_iter()
        .find(|(_, _, elite)| !elite)
        .map(|(_, id, _)| id)
        .unwrap();
    assert_eq!(expected, "mistral-4");

    let tried: Vec<Attempt> = r
        .models
        .iter()
        .filter(|m| m.tier == Tier::CheapGeneralist)
        .flat_map(|m| {
            m.reasoning_levels
                .iter()
                .map(|l| (m.id.clone(), l.clone()))
                .collect::<Vec<_>>()
        })
        .enumerate()
        .map(|(n, (model, level))| {
            attempt(&task, &format!("a-{n}"), "cheap_generalist", &model, &level)
        })
        .collect();
    assert_eq!(tried.len(), 6);
    let candidates = match plan_next(&task, &r, &[], &tried, &policy, now()) {
        Plan::Try {
            tier, candidates, ..
        } => {
            assert_eq!(tier, Tier::CheapGeneralist);
            candidates
        }
        other => panic!("expected compositions at cheap_generalist, got {other:?}"),
    };
    let (mut panels, mut cascades, mut drafts) = (0, 0, 0);
    for c in &candidates {
        let helper = match c {
            Candidate::Panel { judge, .. } => {
                panels += 1;
                judge
            }
            Candidate::Cascade { auditor, .. } => {
                cascades += 1;
                auditor
            }
            Candidate::Draft { finisher, .. } => {
                drafts += 1;
                finisher
            }
            Candidate::Single { .. } => panic!("a single among the compositions"),
        };
        assert_ne!(helper.model_id, "elite-open-1");
        assert_eq!(helper.model_id, expected);
    }
    assert_eq!((panels, cascades, drafts), (1, 1, 1));
}

#[test]
fn a_recorded_attempt_on_frontier_elite_is_still_ranked() {
    let task = generate_task();
    let r = fixture();
    let a = attempt(&task, "a-elite", "frontier", "elite-open-1", "none");
    let d = decide(&task, &r, &[], &[a], &Policy::default(), None, now()).unwrap();
    let ranked: Vec<&str> = d.ranking.iter().map(|e| e.attempt_id.as_str()).collect();
    assert_eq!(ranked, vec!["a-elite"]);
}

#[test]
fn deterministic_tool_serves_a_code_task_in_system_one() {
    let task = code_task();
    let v = with_jev_copy_of_any_shape(fixture_value());
    let r = registry_of(v);
    assert!(validate_registry(&r)
        .iter()
        .any(|i| i.code == "tier1_non_decision_shape" && i.message.contains("jev-any-shape")));
    assert!(r.model("jev-any-shape").unwrap().fits(&task));
    match plan_next(&task, &r, &[], &[], &Policy::default(), now()) {
        Plan::Try {
            tier,
            candidates,
            skipped,
            ..
        } => {
            assert_eq!(tier, Tier::SystemOne);
            assert_eq!(
                candidates,
                vec![Candidate::single("codemod-tool", "none")],
                "only the tool is offered"
            );
            assert!(
                !skipped.iter().any(|s| s.tier == Tier::SystemOne),
                "{skipped:?}"
            );
        }
        other => panic!("expected a system_one try plan, got {other:?}"),
    }
}

#[test]
fn decision_model_never_serves_a_non_decision_task_without_a_tool() {
    let task = code_task();
    let v = without_model(with_jev_copy_of_any_shape(fixture_value()), "codemod-tool");
    let r = registry_of(v);
    assert!(r.model("jev-any-shape").unwrap().fits(&task));
    assert!(r.models.iter().all(|m| !m.is_deterministic_tool()));
    match plan_next(&task, &r, &[], &[], &Policy::default(), now()) {
        Plan::Try {
            tier,
            candidates,
            skipped,
            ..
        } => {
            assert_eq!(tier, Tier::CheapGeneralist);
            let first = &skipped[0];
            assert_eq!(first.tier, Tier::SystemOne);
            assert_eq!(first.reason, SkipReason::ShapeMismatch);
            assert_eq!(first.detail, SHAPE_MISMATCH_DETAIL);
            let offered = serde_json::to_string(&candidates).unwrap();
            assert!(!offered.contains("jev"), "{offered}");
        }
        other => panic!("expected a cheap_generalist try plan, got {other:?}"),
    }
    let moves = adjacent(
        &ModelRef {
            model_id: "deepseek-4.1-flash".to_string(),
            reasoning_level: "none".to_string(),
        },
        &task,
        &r,
        &[],
        &Policy::default(),
        now(),
    );
    assert!(moves
        .moves
        .iter()
        .all(|m| !m.to.model_id.starts_with("jev")));
}

#[test]
fn without_a_tool_in_the_registry_system_one_behaves_as_before() {
    let task = code_task();
    let example = Registry::example();
    let without_tool = registry_of(without_model(fixture_value(), "codemod-tool"));
    let policy = Policy::default();
    let before = plan_next(&task, &example, &[], &[], &policy, now());
    let after = plan_next(&task, &without_tool, &[], &[], &policy, now());
    let skip_of = |p: &Plan| match p {
        Plan::Try { skipped, .. } => skipped[0].clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(skip_of(&before), skip_of(&after));
    assert_eq!(skip_of(&before).detail, SHAPE_MISMATCH_DETAIL);
}

fn now() -> tier_drop_core::UtcInstant {
    tier_drop_core::UtcInstant::parse("2026-12-16T12:00:00Z").expect("a fixed UTC instant")
}

#[test]
fn explicit_kind_model_on_v2_is_refused() {
    for version in ["tier-drop.registry/1", "tier-drop.registry/2"] {
        let mut v = relabel_without_v3_fields(example_value(), version);
        let i = model_index(&v, "jev");
        v["models"][i]["kind"] = json!("model");
        let r = registry_of(v);
        let issues = validate_registry(&r);
        assert_eq!(issues.len(), 1, "{version}: {issues:?}");
        assert_eq!(issues[0].code, "kind_requires_registry_v3");
        assert!(issues[0].message.contains(version), "{}", issues[0].message);
    }
    let mut v3 = fixture_value();
    let i = model_index(&v3, "jev");
    v3["models"][i]["kind"] = json!("model");
    assert_eq!(codes(&registry_of(v3)), Vec::<String>::new());
}

#[test]
fn atlas_route_is_a_v3_field_with_an_export_route_id() {
    let route = "model-atlas:route.omlx-mini.mini-jev@2026.12.16-2";
    let mut v3 = fixture_value();
    let i = model_index(&v3, "jev");
    v3["models"][i]["atlas_route"] = json!(route);
    let r = registry_of(v3.clone());
    assert_eq!(codes(&r), Vec::<String>::new());
    let jev = r.model("jev").unwrap();
    assert_eq!(jev.atlas_route_id(), Some("route.omlx-mini.mini-jev"));
    assert_eq!(jev.atlas_route_export_version(), Some("2026.12.16-2"));
    assert_eq!(
        serde_json::to_value(&r).unwrap()["models"][i]["atlas_route"],
        json!(route)
    );
    for malformed in [
        "route.omlx-mini.mini-jev@2026.12.16-2",
        "model-atlas:jev@2026.12.16-2",
        "model-atlas:route.omlx-mini.Mini-jev@2026.12.16-2",
        "model-atlas:route.omlx-mini.mini-jev",
    ] {
        let mut v = fixture_value();
        v["models"][i]["atlas_route"] = json!(malformed);
        assert_eq!(
            codes(&registry_of(v)),
            vec!["atlas_route_malformed".to_string()],
            "{malformed}"
        );
    }
    for version in ["tier-drop.registry/1", "tier-drop.registry/2"] {
        let mut v = relabel_without_v3_fields(example_value(), version);
        let j = model_index(&v, "jev");
        v["models"][j]["atlas_route"] = json!(route);
        assert_eq!(
            codes(&registry_of(v)),
            vec!["atlas_route_requires_registry_v3".to_string()],
            "{version}"
        );
    }
}
