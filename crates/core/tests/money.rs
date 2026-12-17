use serde_json::{json, Value};
use tier_drop_core::registry::REGISTRY_EXAMPLE_JSON;
use tier_drop_core::{
    decide, schemas, validate_attempt, validate_registry, Attempt, Policy, Registry,
    RoutingDecision, Task,
};

fn task() -> Task {
    serde_json::from_value(json!({
        "task_id": "t-money", "family": "release_notes.draft", "shape": "generate",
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

fn attempt_json(id: &str, model: &str, money: Value) -> Value {
    let mut v = json!({
        "attempt_id": id, "task_id": "t-money", "family": "release_notes.draft",
        "tier": "cheap_generalist",
        "candidate": { "kind": "single", "model_id": model, "reasoning_level": "none" },
        "outcome": "answered",
        "metrics": { "quality": 0.95, "accuracy": 0.95, "completeness": 0.95 },
        "judge": { "kind": "deterministic", "ref": "exact-match" },
        "latency_ms": 500, "tokens": { "input": 100, "output": 20 },
        "input_sha256": "0".repeat(64), "output_sha256": null,
        "rights": { "process": true, "train": true, "send_remote": true, "export": true },
        "eval_item_id": null, "recorded_at": "2026-10-19T11:00:00Z"
    });
    for (k, x) in money.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn parse(id: &str, model: &str, money: Value) -> Result<Attempt, serde_json::Error> {
    serde_json::from_value(attempt_json(id, model, money))
}

fn v2(id: &str, model: &str, cost: Value) -> Attempt {
    parse(
        id,
        model,
        json!({ "schema_version": "tier-drop.attempt/2", "cost_micro_usd": cost }),
    )
    .unwrap()
}

fn v1(id: &str, model: &str, cost_usd: f64) -> Attempt {
    parse(
        id,
        model,
        json!({ "schema_version": "tier-drop.attempt/1", "cost_usd": cost_usd }),
    )
    .unwrap()
}

fn with_latency(mut a: Attempt, ms: u64) -> Attempt {
    a.latency_ms = ms;
    a
}

fn decision(attempts: &[Attempt]) -> RoutingDecision {
    decide(
        &task(),
        &Registry::example(),
        &[],
        attempts,
        &Policy::default(),
        None,
        now(),
    )
    .unwrap()
}

fn json_of(d: &RoutingDecision) -> Value {
    serde_json::to_value(d).unwrap()
}

fn order(d: &RoutingDecision) -> Vec<String> {
    d.ranking.iter().map(|e| e.attempt_id.clone()).collect()
}

fn ranked_cost(a: Attempt) -> Value {
    json_of(&decision(&[a]))["ranking"][0]["cost_micro_usd"].clone()
}

fn model_cost(r: &Registry, id: &str) -> Value {
    let v = serde_json::to_value(r).unwrap();
    v["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == id)
        .unwrap()["cost"]
        .clone()
}

fn property_names(v: &Value, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Object(m) => {
            if let Some(Value::Object(props)) = m.get("properties") {
                for (name, schema) in props {
                    out.push((name.clone(), schema.clone()));
                }
            }
            for x in m.values() {
                property_names(x, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| property_names(x, out)),
        _ => {}
    }
}

fn integer_or_null(schema: &Value) -> bool {
    let kinds: Vec<&str> = match &schema["type"] {
        Value::String(s) => vec![s.as_str()],
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        _ => return false,
    };
    !kinds.is_empty() && kinds.iter().all(|k| *k == "integer" || *k == "null")
}

#[test]
fn money_fields_are_integers_in_every_public_record_schema() {
    let expected = [("registry", 2), ("attempt", 1), ("routing_decision", 3)];
    for (name, schema) in schemas() {
        let mut props = Vec::new();
        property_names(schema.as_value(), &mut props);
        for (field, _) in &props {
            assert!(
                !field.contains("usd") || field.contains("micro_usd"),
                "{name}: float-era money field `{field}` remains"
            );
            assert_ne!(field, "cost_usd", "{name}");
        }
        let money: Vec<&(String, Value)> = props
            .iter()
            .filter(|(f, _)| f.contains("micro_usd"))
            .collect();
        for (field, s) in &money {
            assert!(
                integer_or_null(s),
                "{name}: `{field}` is not integer-or-null: {s}"
            );
        }
        let want = expected
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(0, |(_, c)| *c);
        assert_eq!(money.len(), want, "{name}: money fields {money:?}");
    }
}

#[test]
fn unpriced_attempt_validates_and_ranks_after_priced_and_is_listed() {
    let t = task();
    let r = Registry::example();
    let unpriced = v2("a-unpriced", "qwen-3.8-27b", Value::Null);
    let priced = v2("b-priced", "glm-5.3-flash", json!(5000));
    let zero = v2("c-priced-zero", "deepseek-4.1-flash", json!(0));
    assert_eq!(
        serde_json::to_value(&unpriced).unwrap()["cost_micro_usd"],
        Value::Null
    );
    assert_eq!(validate_attempt(&t, &unpriced, &r), vec![]);

    let d = decision(&[unpriced.clone(), priced.clone()]);
    assert_eq!(order(&d), vec!["b-priced", "a-unpriced"]);
    assert_eq!(d.winner.as_ref().unwrap().attempt_id, "b-priced");
    let v = json_of(&d);
    assert_eq!(v["unpriced"], json!(["a-unpriced"]));
    assert!(v["ranking"][1]["cost_micro_usd"].is_null());
    assert!(v["ranking"][1]
        .as_object()
        .unwrap()
        .contains_key("cost_micro_usd"));

    let d = decision(&[unpriced.clone(), priced, zero]);
    assert_eq!(order(&d), vec!["c-priced-zero", "b-priced", "a-unpriced"]);
    let v = json_of(&d);
    assert_eq!(v["winner"]["score"]["cost_micro_usd"], json!(0));
    assert_eq!(v["unpriced"], json!(["a-unpriced"]));

    let alone = json_of(&decision(&[unpriced]));
    assert!(alone["winner"]["score"]["cost_micro_usd"].is_null());
    assert!(alone["winner"]["score"]
        .as_object()
        .unwrap()
        .contains_key("cost_micro_usd"));
    assert_eq!(alone["unpriced"], json!(["a-unpriced"]));

    let none_unpriced = json_of(&decision(&[v2("x", "glm-5.3-flash", json!(1))]));
    assert!(none_unpriced.get("unpriced").is_none());
}

#[test]
fn unpriced_attempts_tie_break_by_latency_after_the_priced_ones() {
    let slow = with_latency(v2("a-slow", "qwen-3.8-27b", Value::Null), 900);
    let fast = with_latency(v2("b-fast", "glm-5.3-flash", Value::Null), 100);
    let priced = with_latency(v2("c-priced", "deepseek-4.1-flash", json!(7)), 5000);
    let d = decision(&[slow, fast, priced]);
    assert_eq!(order(&d), vec!["c-priced", "b-fast", "a-slow"]);
}

#[test]
fn cost_basis_is_a_closed_type_and_a_local_run_is_unpriced_wall_time() {
    let t = task();
    let r = Registry::example();
    let with_basis = |basis: Value| {
        parse(
            "a",
            "qwen-3.8-27b",
            json!({
                "schema_version": "tier-drop.attempt/2",
                "cost_micro_usd": null,
                "cost_basis": basis
            }),
        )
    };
    let local = with_basis(json!({ "kind": "wall_time", "wall_time_ms": 812 })).unwrap();
    let v = serde_json::to_value(&local).unwrap();
    assert_eq!(
        v["cost_basis"],
        json!({ "kind": "wall_time", "wall_time_ms": 812 })
    );
    assert!(v["cost_micro_usd"].is_null());
    assert!(v.as_object().unwrap().contains_key("cost_micro_usd"));
    assert_eq!(validate_attempt(&t, &local, &r), vec![]);
    let back: Attempt = serde_json::from_value(v).unwrap();
    assert_eq!(back, local);

    let tariff = with_basis(json!({ "kind": "tariff" })).unwrap();
    assert_eq!(
        serde_json::to_value(&tariff).unwrap()["cost_basis"],
        json!({ "kind": "tariff" })
    );
    assert!(with_basis(json!({ "kind": "energy" })).is_err());
    assert!(with_basis(json!({ "kind": "wall_time" })).is_err());
    assert!(with_basis(json!({ "kind": "wall_time", "wall_time_ms": -1 })).is_err());
    assert!(with_basis(json!({ "kind": "tariff", "wall_time_ms": 5 })).is_err());
    assert!(with_basis(json!("tariff")).is_err());

    let no_basis = v2("n", "qwen-3.8-27b", Value::Null);
    assert!(serde_json::to_value(&no_basis)
        .unwrap()
        .get("cost_basis")
        .is_none());

    let codes = |a: &Attempt| -> Vec<String> {
        validate_attempt(&t, a, &r)
            .into_iter()
            .map(|i| i.code)
            .collect()
    };
    assert_eq!(codes(&tariff), vec!["tariff_basis_without_cost"]);
    let wall_time_priced = parse(
        "w",
        "qwen-3.8-27b",
        json!({
            "schema_version": "tier-drop.attempt/2",
            "cost_micro_usd": 10,
            "cost_basis": { "kind": "wall_time", "wall_time_ms": 5 }
        }),
    )
    .unwrap();
    assert_eq!(codes(&wall_time_priced), vec!["wall_time_basis_with_cost"]);
}

#[test]
fn attempt_v1_lines_read_as_micro_usd_rounded_half_to_even() {
    let micro = |usd: f64| ranked_cost(v1("a", "glm-5.3-flash", usd));
    assert_eq!(micro(0.25), json!(250_000));
    assert_eq!(micro(0.001), json!(1_000));
    assert_eq!(micro(1.5), json!(1_500_000));
    assert_eq!(micro(0.0000025), json!(2));
    assert_eq!(micro(0.0000035), json!(4));
    assert_eq!(micro(0.0000045), json!(4));
    assert_eq!(micro(0.0000016), json!(2));
    assert_eq!(micro(0.0000014), json!(1));
    assert_eq!(micro(0.00000250001), json!(3));
    assert_eq!(micro(0.0000004), json!(0));
    assert_eq!(micro(123456.789), json!(123_456_789_000u64));

    for bad in [-0.5, f64::NAN] {
        let line = attempt_json(
            "a",
            "glm-5.3-flash",
            json!({ "schema_version": "tier-drop.attempt/1", "cost_usd": bad }),
        );
        assert!(serde_json::from_value::<Attempt>(line).is_err(), "{bad}");
    }
}

#[test]
fn attempt_v1_zero_on_a_local_deployment_reads_as_unpriced() {
    let local = ranked_cost(v1("l", "qwen-3.8-27b", 0.0));
    assert!(local.is_null(), "{local}");
    let remote = ranked_cost(v1("r", "glm-5.3-flash", 0.0));
    assert_eq!(remote, json!(0));
    assert_eq!(ranked_cost(v1("t", "qwen-3.8-27b", 0.0000004)), json!(0));
    assert_eq!(ranked_cost(v1("p", "qwen-3.8-27b", 0.25)), json!(250_000));

    let d = decision(&[
        v1("a-old-local", "qwen-3.8-27b", 0.0),
        v1("b-old-remote", "glm-5.3-flash", 0.0),
    ]);
    assert_eq!(order(&d), vec!["b-old-remote", "a-old-local"]);
    assert_eq!(json_of(&d)["unpriced"], json!(["a-old-local"]));
}

#[test]
fn attempt_cost_fields_must_match_the_declared_version() {
    let read = |money: Value| parse("a", "jev", money);
    assert!(read(json!({ "cost_usd": 0.5 })).is_ok());
    assert!(read(json!({ "cost_micro_usd": 5 })).is_ok());
    assert!(read(json!({ "cost_micro_usd": null })).is_ok());
    assert!(read(json!({})).is_err());
    assert!(read(json!({ "cost_usd": 0.5, "cost_micro_usd": 500000 })).is_err());
    assert!(read(json!({ "schema_version": "tier-drop.attempt/2", "cost_usd": 0.5 })).is_err());
    assert!(read(json!({ "schema_version": "tier-drop.attempt/1", "cost_micro_usd": 5 })).is_err());
    assert!(read(json!({ "schema_version": "tier-drop.attempt/2" })).is_err());
    let newer = read(json!({ "schema_version": "tier-drop.attempt/3", "cost_micro_usd": 5 }))
        .unwrap_err()
        .to_string();
    assert!(
        newer.contains("tier-drop.attempt/3") && newer.contains("tier-drop.attempt/2"),
        "{newer}"
    );
    assert!(read(json!({ "cost_micro_usd": 5.5 })).is_err());
    assert!(read(json!({ "cost_micro_usd": -5 })).is_err());
}

fn registry_with_costs(
    version: &str,
    local: Value,
    remote: Value,
) -> Result<Registry, serde_json::Error> {
    let mut v: Value = serde_json::from_str(REGISTRY_EXAMPLE_JSON).unwrap();
    v["schema_version"] = json!(version);
    for m in v["models"].as_array_mut().unwrap() {
        m.as_object_mut().unwrap().remove("lineage");
        m.as_object_mut().unwrap().remove("atlas_ref");
        let remote_model = matches!(
            m["deployment_id"].as_str().unwrap(),
            "zai" | "anthropic" | "openai" | "deepseek" | "mistral" | "moonshot" | "alibaba"
        );
        m["cost"] = if remote_model {
            remote.clone()
        } else {
            local.clone()
        };
    }
    serde_json::from_value(v)
}

#[test]
fn example_registry_prices_remote_models_in_micro_usd_and_leaves_local_unpriced() {
    let v: Value = serde_json::from_str(REGISTRY_EXAMPLE_JSON).unwrap();
    let r = Registry::example();
    assert_eq!(validate_registry(&r), vec![]);
    let mut remote_seen = 0;
    let mut local_seen = 0;
    for m in v["models"].as_array().unwrap() {
        let id = m["id"].as_str().unwrap();
        let deployment = r.deployment(m["deployment_id"].as_str().unwrap()).unwrap();
        let cost = &m["cost"];
        match deployment.locality {
            tier_drop_core::Locality::Local => {
                local_seen += 1;
                assert!(
                    cost.is_null(),
                    "local model `{id}` must be unpriced: {cost}"
                );
                assert!(model_cost(&r, id).is_null());
            }
            tier_drop_core::Locality::Remote => {
                remote_seen += 1;
                for key in ["input_micro_usd_per_mtok", "output_micro_usd_per_mtok"] {
                    assert!(cost[key].is_u64(), "remote model `{id}` {key}: {cost}");
                }
                assert_eq!(cost.as_object().unwrap().len(), 2, "{id}");
            }
        }
    }
    assert!(
        remote_seen >= 8 && local_seen >= 7,
        "{remote_seen} {local_seen}"
    );
    assert_eq!(
        model_cost(&r, "deepseek-4.1-flash"),
        json!({ "input_micro_usd_per_mtok": 100_000, "output_micro_usd_per_mtok": 400_000 })
    );
}

#[test]
fn registry_v1_float_tariffs_convert_to_micro_usd_half_to_even() {
    let tariff = |input: f64, output: f64| {
        let r = registry_with_costs(
            "tier-drop.registry/1",
            Value::Null,
            json!({ "input_usd_per_mtok": input, "output_usd_per_mtok": output }),
        )
        .unwrap();
        let c = model_cost(&r, "glm-5.3");
        (
            c["input_micro_usd_per_mtok"].clone(),
            c["output_micro_usd_per_mtok"].clone(),
        )
    };
    assert_eq!(tariff(0.435, 0.87), (json!(435_000), json!(870_000)));
    assert_eq!(tariff(0.4350006, 0.0), (json!(435_001), json!(0)));
    assert_eq!(
        tariff(0.4350005, 0.4350015),
        (json!(435_000), json!(435_002))
    );
    assert_eq!(tariff(0.4350004, 25.0), (json!(435_000), json!(25_000_000)));
    let bad = |cost: Value| registry_with_costs("tier-drop.registry/2", Value::Null, cost).is_err();
    assert!(bad(
        json!({ "input_usd_per_mtok": -0.1, "output_usd_per_mtok": 0.1 })
    ));
    assert!(bad(
        json!({ "input_usd_per_mtok": 0.1, "input_micro_usd_per_mtok": 100000, "output_micro_usd_per_mtok": 1 })
    ));
    assert!(bad(json!({ "input_micro_usd_per_mtok": 100000 })));
    assert!(bad(
        json!({ "input_micro_usd_per_mtok": 1.5, "output_micro_usd_per_mtok": 1 })
    ));
    assert!(bad(
        json!({ "input_micro_usd_per_mtok": -1, "output_micro_usd_per_mtok": 1 })
    ));
}

#[test]
fn registry_v1_zero_tariff_on_a_local_deployment_reads_as_unpriced() {
    let zero = json!({ "input_usd_per_mtok": 0.0, "output_usd_per_mtok": 0.0 });
    let v1 = registry_with_costs("tier-drop.registry/1", zero.clone(), zero.clone()).unwrap();
    assert!(model_cost(&v1, "qwen-3.8-27b").is_null());
    assert_eq!(
        model_cost(&v1, "glm-5.3"),
        json!({ "input_micro_usd_per_mtok": 0, "output_micro_usd_per_mtok": 0 })
    );
    let v2 = registry_with_costs("tier-drop.registry/2", zero.clone(), zero).unwrap();
    assert_eq!(
        model_cost(&v2, "qwen-3.8-27b"),
        json!({ "input_micro_usd_per_mtok": 0, "output_micro_usd_per_mtok": 0 })
    );
}

#[test]
fn earlier_decision_records_still_parse_with_money_converted() {
    let candidate =
        json!({ "kind": "single", "model_id": "glm-5.3-flash", "reasoning_level": "none" });
    let record = |version: &str| {
        json!({
            "schema_version": version, "decision_id": "rd-0000000000000000", "task_id": "t",
            "family": "f", "ladder": ["cheap_generalist"], "tiers": [],
            "winner": { "candidate": candidate, "attempt_id": "a",
                "floor_result": { "attempt_id": "a", "passed": true, "failures": [] },
                "score": { "quality": 0.95, "cost_usd": 0.25, "latency_ms": 5 } },
            "ranking": [{ "candidate": candidate, "attempt_id": "a", "quality": 0.95, "cost_usd": 0.25, "latency_ms": 5 }],
            "unmeasured": [{ "candidate": candidate, "attempt_id": "u", "missing_metrics": ["accuracy"], "cost_usd": 0.0000035, "latency_ms": 5 }],
            "review": "strict", "policy_sha256": "0".repeat(64),
            "decided_at": "2026-10-19T11:00:00Z", "record_sha256": "0".repeat(64)
        })
    };
    for version in [
        "tier-drop.routing_decision/1",
        "tier-drop.routing_decision/2",
    ] {
        let d: RoutingDecision = serde_json::from_value(record(version)).unwrap();
        let v = json_of(&d);
        assert_eq!(v["schema_version"], version);
        assert_eq!(v["ranking"][0]["cost_micro_usd"], json!(250_000));
        assert_eq!(v["winner"]["score"]["cost_micro_usd"], json!(250_000));
        assert_eq!(v["unmeasured"][0]["cost_micro_usd"], json!(4));
        assert!(v.get("unpriced").is_none());
    }
    let mut v3 = record("tier-drop.routing_decision/3");
    v3["winner"]["score"] = json!({ "quality": 0.95, "cost_micro_usd": null, "latency_ms": 5 });
    v3["ranking"][0] = json!({ "candidate": candidate, "attempt_id": "a", "quality": 0.95, "cost_micro_usd": null, "latency_ms": 5 });
    v3["unmeasured"][0] = json!({ "candidate": candidate, "attempt_id": "u", "missing_metrics": ["accuracy"], "cost_micro_usd": 12, "latency_ms": 5 });
    v3["unpriced"] = json!(["a"]);
    let d: RoutingDecision = serde_json::from_value(v3.clone()).unwrap();
    let v = json_of(&d);
    assert!(v["ranking"][0]["cost_micro_usd"].is_null());
    assert_eq!(v["unmeasured"][0]["cost_micro_usd"], json!(12));
    assert_eq!(v["unpriced"], json!(["a"]));
    assert_eq!(v, v3);

    let mut both = record("tier-drop.routing_decision/2");
    both["ranking"][0]["cost_micro_usd"] = json!(1);
    assert!(serde_json::from_value::<RoutingDecision>(both).is_err());
    let mut neither = record("tier-drop.routing_decision/3");
    neither["ranking"][0]
        .as_object_mut()
        .unwrap()
        .remove("cost_usd");
    assert!(serde_json::from_value::<RoutingDecision>(neither).is_err());
}

#[test]
fn new_decisions_carry_the_third_version() {
    let d = decision(&[v2("a", "glm-5.3-flash", json!(3))]);
    let v = json_of(&d);
    assert_eq!(v["schema_version"], "tier-drop.routing_decision/3");
    assert_eq!(v["ranking"][0]["cost_micro_usd"], 3);
    assert_eq!(v["winner"]["score"]["cost_micro_usd"], 3);
    let back: RoutingDecision = serde_json::from_value(v).unwrap();
    assert_eq!(back, d);
}

fn now() -> tier_drop_core::UtcInstant {
    tier_drop_core::UtcInstant::parse("2026-12-16T12:00:00Z").expect("a fixed UTC instant")
}
