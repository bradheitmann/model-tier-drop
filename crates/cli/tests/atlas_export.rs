//! S-12/T-25, S-13, seam-sync-1, S-16, S-17 and S-18: the pinned model-atlas export mapped to
//! tier-drop registry facts.
//!
//! Facts that moved with earlier pins are kept: `route.deepseek.deepseek-flash` belongs to the card
//! `deepseek-v4.1-flash`, so the card `deepseek-v4-flash` has no route at all; and the glm-5.3-flash
//! route states the same Coding Plan `unknown` on all three price members, so its reason states each
//! distinct reason once. The `observations.role_outcomes` tables are ignored by the reader: reading
//! them into resolved facts is out of scope for this slice.

use std::path::Path;

use serde_json::{json, Value};
use tier_drop_cli::atlas::{resolve, route_facts, Cost, CostBasis, Export};

const FIXTURE: &str = include_str!("fixtures/model-atlas-export-2026.12.16-2.json");
const PINNED_SHA256: &str = "10e8b0bafd5facdf51643e9eee84f6e57e8475d22592bddbf872028e20650f40";
const PINNED_VERSION: &str = "2026.12.16-2";
const REPLACED_FIXTURE: &str = "model-atlas-export-2026.11.17-7.json";
const MANIFEST_DIR: &str = env!("CARGO_MANIFEST_DIR");

const CARD_IDS: [&str; 15] = [
    "caveling-2-mini",
    "deepseek-v4-flash",
    "deepseek-v4-pro",
    "deepseek-v4.1-flash",
    "glm-5.3-flash",
    "gpt-6.1-terra",
    "holo4-35b-a3b",
    "inkling-2-mini",
    "mimo-v2.6-distill-qwen-9b",
    "nvidia-nemotron-3.5-lightning-30b-a3b",
    "qwen3.8-27b",
    "qwen4-35b-a3b",
    "tiel-coder-35b-a3b",
    "xiaomi-mimo-v2.6-flash",
    "xiaomi-mimo-v2.6-pro",
];
const S20_CARD_IDS: [&str; 8] = [
    "deepseek-v4-flash",
    "deepseek-v4-pro",
    "deepseek-v4.1-flash",
    "glm-5.3-flash",
    "gpt-6.1-terra",
    "qwen3.8-27b",
    "xiaomi-mimo-v2.6-flash",
    "xiaomi-mimo-v2.6-pro",
];
const FREE_ROUTE: &str = "route.openrouter.nvidia-nemotron-3-5-super-vl-free";
const FREE_ROUTE_WITH_CARD: &str = "route.openrouter.nvidia-nemotron-3-5-super-vl";
const LIST_ROUTE: &str = "route.deepseek.deepseek-flash";
const LIST_ROUTE_CARD: &str = "deepseek-v4.1-flash";
const LOCAL_ONLY_FLASH_CARD: &str = "deepseek-v4-flash";
const GLM_ROUTE: &str = "route.zai-coding-plan.glm-5-3-flash";
const MIMO_PRO_CARD: &str = "xiaomi-mimo-v2.6-pro";
const MIMO_PRO_ROUTE: &str = "route.openrouter.xiaomi-mimo-v2-6-pro";
const TERRA_CARD: &str = "gpt-6.1-terra";
const TERRA_ROUTE: &str = "route.openai.gpt-6-1-terra";

fn sha256(bytes: &[u8]) -> String {
    tier_drop_core::sha256_hex(bytes)
}

fn pinned() -> Export {
    Export::parse(FIXTURE).expect("the pinned export parses")
}

/// The pinned export as a mutable JSON value.
fn pinned_value() -> Value {
    serde_json::from_str(FIXTURE).expect("the pinned export is JSON")
}

/// A derived copy: `edit` changes one part of the value, which is re-serialized in memory.
fn derived(edit: impl FnOnce(&mut Value)) -> Export {
    let mut value = pinned_value();
    edit(&mut value);
    let text = serde_json::to_string(&value).expect("the derived copy serializes");
    Export::parse(&text).expect("the derived copy parses")
}

/// The index of the record with this id in a derived value.
fn record_index(value: &Value, id: &str) -> usize {
    value["records"]
        .as_array()
        .expect("records is a list")
        .iter()
        .position(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no record `{id}`"))
}

/// The `stale` flag the export writes on the record with this id, read from the fixture.
fn record_stale(value: &Value, id: &str) -> bool {
    value["records"][record_index(value, id)]["stale"] == json!(true)
}

/// The route ids the export says serve this card.
fn route_ids_for_card(value: &Value, card_id: &str) -> Vec<String> {
    value["records"]
        .as_array()
        .expect("records is a list")
        .iter()
        .filter(|r| r["kind"] == json!("route") && r["card"] == json!(card_id))
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect()
}

/// How many records of this kind the export marks stale.
fn stale_records_of_kind(value: &Value, kind: &str) -> usize {
    value["records"]
        .as_array()
        .expect("records is a list")
        .iter()
        .filter(|r| r["kind"] == json!(kind) && r["stale"] == json!(true))
        .count()
}

#[test]
fn atlas_fixture_matches_pinned_sha256() {
    assert_eq!(
        sha256(FIXTURE.as_bytes()),
        PINNED_SHA256,
        "the vendored fixture is not the pinned export"
    );
    let export = pinned();
    assert_eq!(export.schema, "model-atlas.export/1");
    assert_eq!(export.export_version, PINNED_VERSION);
    assert_eq!(
        export.cards().len(),
        15,
        "export 2026.12.16-2 holds fifteen cards"
    );
    assert_eq!(
        export.routes().len(),
        134,
        "export 2026.12.16-2 carries one hundred and thirty-four routes"
    );

    assert_eq!(
        pinned_value()["records"]
            .as_array()
            .expect("records is a list")
            .iter()
            .filter(|r| r["kind"] == json!("provider"))
            .count(),
        18,
        "export 2026.12.16-2 carries eighteen providers"
    );

    // This is the first pinned export whose producer marks records stale itself. The inventory is
    // checked here so the staleness tests below cannot pass vacuously on an export that has no
    // stale record; the resolved expectation itself is derived in `atlas_every_card_resolves`.
    let value = pinned_value();
    assert_eq!(
        stale_records_of_kind(&value, "provider"),
        11,
        "eleven of the eighteen providers are stale"
    );
    assert_eq!(
        stale_records_of_kind(&value, "route"),
        86,
        "eighty-six of the one hundred and thirty-four routes are stale"
    );
    assert_eq!(
        stale_records_of_kind(&value, "card"),
        7,
        "seven of the fifteen card records are stale"
    );

    // The re-pin replaced the previous fixture in one commit; the old bytes are not in the tree.
    let old = Path::new(MANIFEST_DIR)
        .join("tests")
        .join("fixtures")
        .join(REPLACED_FIXTURE);
    assert!(
        !old.exists(),
        "the 2026.11.17-7 fixture must be removed with git rm, not kept beside the pin"
    );

    // One changed character of a fact value changes the digest, so the pin catches a hand edit.
    let mut edited = pinned_value();
    let i = record_index(&edited, "qwen3.8-27b");
    edited["records"][i]["open_weight"]["value"] = json!(false);
    let bytes = serde_json::to_string(&edited).unwrap();
    assert_ne!(sha256(bytes.as_bytes()), PINNED_SHA256);
}

#[test]
fn atlas_every_card_resolves() {
    let export = pinned();
    let value = pinned_value();
    // The list is the export's own card list: a card added to or dropped from either one is a
    // fact the pin has to answer for.
    assert_eq!(
        CARD_IDS.len(),
        export.cards().len(),
        "the card list and the pinned export disagree"
    );
    let mut exported: Vec<String> = export.cards().into_iter().map(|c| c.id).collect();
    exported.sort();
    assert_eq!(exported, CARD_IDS, "the card list is not the export's");
    for id in CARD_IDS {
        let card = export.card(id).unwrap_or_else(|| panic!("no card `{id}`"));
        let facts = resolve(&card, None);
        assert!(
            facts.issues.iter().all(|i| i.code != "atlas_fact_missing"),
            "{id}: {:?}",
            facts.issues
        );
        assert_eq!(facts.card_id, id);
        // Staleness is the export's own: the card's record flag, or the flag on any route that
        // serves it. Read from the fixture, never asserted false.
        let own = record_stale(&value, id);
        let routes = route_ids_for_card(&value, id);
        let any_route_stale = routes.iter().any(|route| record_stale(&value, route));
        assert_eq!(
            facts.stale,
            own || any_route_stale,
            "{id}: resolved staleness must follow the export's own flags"
        );
        if routes.is_empty() {
            assert_eq!(
                facts.stale, own,
                "{id}: a card read with no route keeps its own record's flag"
            );
        }
        if id == TERRA_CARD {
            assert!(
                !facts.open_weight.is_known(),
                "{id}: the export states no weight availability"
            );
            assert!(facts.open_weight.reason().is_some_and(|r| !r.is_empty()));
        } else {
            assert!(
                facts.open_weight.is_known(),
                "{id}: open_weight should be known"
            );
            let source = facts
                .open_weight
                .source()
                .expect("a Known fact names its source");
            assert!(export.known_sources().contains(source), "{id}: {source}");
            if S20_CARD_IDS.contains(&id) {
                assert_eq!(source, "src.models-dev-api");
            }
        }
        // Every Unknown fact states model-atlas's reason rather than an invented value.
        for reason in [
            facts.context_window.reason(),
            facts.reasoning_levels.reason(),
            facts.lineage.architecture.reason(),
        ]
        .into_iter()
        .flatten()
        {
            assert!(
                !reason.is_empty(),
                "{id}: an Unknown fact always gives a reason"
            );
        }
    }
    // The one card whose architecture the export states carries a Known architecture.
    let qwen = resolve(&export.card("qwen3.8-27b").unwrap(), None);
    assert_eq!(
        qwen.lineage.architecture.value().map(String::as_str),
        Some("Qwen3_5ForConditionalGeneration")
    );
}

#[test]
fn atlas_route_costs_carry_basis() {
    let export = pinned();

    // A listed price: the basis is `list` and the route is not free.
    let (cost, issues) = export
        .route_cost(LIST_ROUTE)
        .unwrap_or_else(|| panic!("no route `{LIST_ROUTE}`"));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(cost.route_id, LIST_ROUTE);
    assert_eq!(cost.cost_basis, CostBasis::List);
    assert_eq!(cost.is_free.value(), Some(&false));
    assert_eq!(
        cost.cost.value(),
        Some(&Cost {
            input_usd_per_mtok: 0.15,
            output_usd_per_mtok: 0.6,
        })
    );
    assert_eq!(cost.cost.source(), Some("src.deepseek-pricing"));

    // A free route priced from the paid route of the same model: `implied`, free, 0.15/0.5.
    let (cost, issues) = export
        .route_cost(FREE_ROUTE)
        .unwrap_or_else(|| panic!("no route `{FREE_ROUTE}`"));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(cost.cost_basis, CostBasis::Implied);
    assert_eq!(cost.is_free.value(), Some(&true));
    assert_eq!(
        cost.cost.value(),
        Some(&Cost {
            input_usd_per_mtok: 0.15,
            output_usd_per_mtok: 0.5,
        })
    );

    // The same card's paid route is `list`, and a route with no card still resolves by its id.
    let (paid, _) = export.route_cost(FREE_ROUTE_WITH_CARD).unwrap();
    assert_eq!(paid.cost_basis, CostBasis::List);
    assert_eq!(paid.is_free.value(), Some(&false));
    assert_eq!(paid.card_id, None, "this route names no card");
    assert!(paid.cost.is_known());

    // A card resolved through its route carries that route's cost and the route's context.
    let card = export.card(LIST_ROUTE_CARD).unwrap();
    let route = export.route(LIST_ROUTE).unwrap();
    let facts = resolve(&card, Some(&route));
    assert_eq!(facts.routes.len(), 1);
    assert_eq!(facts.routes[0].cost_basis, CostBasis::List);
    assert_eq!(facts.cost.value(), facts.routes[0].cost.value());
    assert_eq!(facts.context_window.value(), Some(&1_048_576));
    assert!(facts.issues.is_empty(), "{:?}", facts.issues);
}

/// seam-sync-1: the OpenRouter route for `qwen3.8-27b`, new in export 2026.11.02-3, resolves for
/// its card through the card's own route list, with the basis and free flag the export states.
#[test]
fn atlas_qwen_route_cost_resolves() {
    const QWEN_ROUTE: &str = "route.openrouter.qwen-qwen3-8-27b";
    const QWEN_CARD: &str = "qwen3.8-27b";
    let export = pinned();

    // Read by route id: a list price of 0.15 in and 1.875 out, not free.
    let (cost, issues) = export
        .route_cost(QWEN_ROUTE)
        .unwrap_or_else(|| panic!("no route `{QWEN_ROUTE}`"));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(cost.card_id.as_deref(), Some(QWEN_CARD));
    assert_eq!(cost.cost_basis, CostBasis::List);
    assert_eq!(cost.is_free.value(), Some(&false));
    assert_eq!(
        cost.cost.value(),
        Some(&Cost {
            input_usd_per_mtok: 0.15,
            output_usd_per_mtok: 1.875,
        })
    );
    assert_eq!(cost.cost.source(), Some("src.openrouter-qwen-endpoints"));

    let card = export
        .card(QWEN_CARD)
        .expect("the pinned export holds the card");
    let facts = resolve(&card, None);
    assert_eq!(facts.routes.len(), 4, "{:?}", facts.routes);
    let listed = facts
        .routes
        .iter()
        .find(|r| r.route_id == QWEN_ROUTE)
        .expect("the card's route list holds the route");
    assert_eq!(listed.cost_basis, CostBasis::List);
    assert_eq!(listed.is_free.value(), Some(&false));
    let route = export.route(QWEN_ROUTE).unwrap();
    let facts = resolve(&card, Some(&route));
    assert_eq!(facts.cost.value(), cost.cost.value());
    assert!(facts.issues.is_empty(), "{:?}", facts.issues);
}

#[test]
fn atlas_implied_price_zero_is_an_issue() {
    // model-atlas D-A, fixed in -4: an implied price of 0 is not a real zero.
    let export = derived(|v| {
        let i = record_index(v, FREE_ROUTE);
        v["records"][i]["tariff"]["input_usd_per_mtok"]["value"] = json!(0.0);
        v["records"][i]["tariff"]["output_usd_per_mtok"]["value"] = json!(0.0);
    });
    let (cost, issues) = export
        .route_cost(FREE_ROUTE)
        .unwrap_or_else(|| panic!("no route `{FREE_ROUTE}`"));
    assert!(
        issues.iter().any(|i| i.code == "atlas_implied_price_zero"),
        "{issues:?}"
    );
    assert_eq!(cost.cost_basis, CostBasis::Implied);
    assert_ne!(
        cost.cost.value(),
        Some(&Cost {
            input_usd_per_mtok: 0.0,
            output_usd_per_mtok: 0.0,
        }),
        "an implied 0 must never be taken as a real price"
    );
    assert!(
        cost.cost.reason().is_some(),
        "the cost is Unknown with a reason"
    );
}

/// S-16: the pin moved `route.deepseek.deepseek-flash` from `deepseek-v4-flash` to the new card
/// `deepseek-v4.1-flash`, and the old card is left with no route at all.
#[test]
fn atlas_flash_route_belongs_to_v41() {
    let export = pinned();

    let route = export
        .route(LIST_ROUTE)
        .unwrap_or_else(|| panic!("no route `{LIST_ROUTE}`"));
    assert_eq!(route.card.as_deref(), Some(LIST_ROUTE_CARD));
    assert_eq!(route.card_unknown, None);

    // Resolved by route id, the route names its card and carries a listed price.
    let (cost, issues) = export.route_cost(LIST_ROUTE).unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(cost.card_id.as_deref(), Some(LIST_ROUTE_CARD));
    assert_eq!(cost.cost_basis, CostBasis::List);
    assert!(cost.cost.is_known());

    // The card it belongs to resolves the same single route, so its cost is that route's price.
    let v41 = resolve(&export.card(LIST_ROUTE_CARD).unwrap(), None);
    assert_eq!(v41.routes.len(), 1, "{:?}", v41.routes);
    assert_eq!(v41.routes[0].route_id, LIST_ROUTE);
    assert_eq!(v41.cost.value(), cost.cost.value());

    let old = export
        .card(LOCAL_ONLY_FLASH_CARD)
        .unwrap_or_else(|| panic!("no card `{LOCAL_ONLY_FLASH_CARD}`"));
    let facts = resolve(&old, None);
    assert_eq!(facts.routes.len(), 1, "{:?}", facts.routes);
    assert_eq!(facts.routes[0].route_id, "route.ds4.deepseek-v4-flash");
    assert_eq!(facts.cost.value(), None);
    assert_eq!(
        facts.cost.reason(),
        Some("local serving: no per-token price")
    );
    let text = serde_json::to_string(&facts.cost).unwrap();
    assert!(
        !text.contains("0.0"),
        "a card with an unpriced route is never zero: {text}"
    );
}

/// S-16: the glm-5.3-flash route states the same Coding Plan `unknown` on all three price members.
/// Joined plainly, the reason repeats the clause; it states each distinct reason once and the
/// cost stays Unknown (a subscription's zero marginal price is not a measured bill).
#[test]
fn atlas_unknown_cost_reason_has_no_repeated_clause() {
    const CLAUSE: &str = "Coding Plan subscription";
    let export = pinned();

    let (cost, issues) = export
        .route_cost(GLM_ROUTE)
        .unwrap_or_else(|| panic!("no route `{GLM_ROUTE}`"));
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(cost.cost_basis, CostBasis::Actual);

    // Unknown, and never Known(0): the reason is the fact, not an invented zero.
    assert_eq!(cost.cost.value(), None, "the plan's tariff is Unknown");
    assert_ne!(
        cost.cost.value(),
        Some(&Cost {
            input_usd_per_mtok: 0.0,
            output_usd_per_mtok: 0.0,
        }),
        "an unknown tariff is never taken as a real zero"
    );
    let reason = cost
        .cost
        .reason()
        .expect("the cost is Unknown with a reason");
    assert!(!reason.is_empty());

    // Each distinct reason appears once. A plain join of the input and output reasons repeats it.
    assert_eq!(
        reason.matches(CLAUSE).count(),
        1,
        "the reason repeats the clause: {reason}"
    );
    // The fuller of the two reasons survives: the output reason is contained in it, so dropping the
    // contained copy loses nothing.
    assert!(
        reason.contains("not a measured bill"),
        "the fuller reason was dropped: {reason}"
    );

    let card = export.card("glm-5.3-flash").unwrap();
    let route = export.route(GLM_ROUTE).unwrap();
    let facts = resolve(&card, Some(&route));
    assert_eq!(facts.routes.len(), 2, "{:?}", facts.routes);
    assert_eq!(facts.cost.value(), None);
    let card_reason = facts
        .cost
        .reason()
        .expect("the card's cost states a reason");
    assert_eq!(card_reason.matches(CLAUSE).count(), 1, "{card_reason}");

    let unnamed = resolve(&card, None);
    assert_eq!(unnamed.cost.value(), None);
    assert_eq!(
        unnamed.cost.reason(),
        Some("several routes: pass one to resolve")
    );
}

#[test]
fn atlas_mimo_pro_route_resolves() {
    let export = pinned();
    let value = pinned_value();

    let card = export
        .card(MIMO_PRO_CARD)
        .unwrap_or_else(|| panic!("no card `{MIMO_PRO_CARD}`"));
    let route = export
        .route(MIMO_PRO_ROUTE)
        .unwrap_or_else(|| panic!("no route `{MIMO_PRO_ROUTE}`"));
    assert_eq!(route.card.as_deref(), Some(MIMO_PRO_CARD));

    let facts = resolve(&card, Some(&route));
    assert!(facts.issues.is_empty(), "{:?}", facts.issues);
    assert_eq!(facts.card_id, MIMO_PRO_CARD);
    assert_eq!(facts.route_id.as_deref(), Some(MIMO_PRO_ROUTE));

    // The price is Known, with the source the export holds for it.
    assert_eq!(
        facts.cost.value(),
        Some(&Cost {
            input_usd_per_mtok: 0.435,
            output_usd_per_mtok: 0.87,
        })
    );
    let source = facts.cost.source().expect("a Known cost names its source");
    assert_eq!(source, "src.models-dev-api");
    assert!(
        export.known_sources().contains(source),
        "{source} must resolve in the export"
    );

    // The maker is Known; no reasoning levels are stated, and the reason is the export's own.
    assert_eq!(
        facts.lineage.maker.value().map(String::as_str),
        Some("xiaomi")
    );
    assert!(!facts.lineage.maker_free_text);
    assert_eq!(facts.reasoning_levels.value(), None);
    let reason = facts
        .reasoning_levels
        .reason()
        .expect("an Unknown fact states the export's reason");
    assert!(reason.contains("name no levels"), "{reason}");
    assert_eq!(facts.lineage.key(), None, "the architecture is not stated");

    // The context is the value the route itself states, not the card's and not a conversion.
    let route_stated = value["records"][record_index(&value, MIMO_PRO_ROUTE)]
        ["context_offered_tokens"]["value"]
        .as_u64()
        .expect("the route states a context");
    assert_eq!(facts.context_window.value(), Some(&route_stated));
    assert_eq!(facts.context_window.value(), Some(&1_050_000));
    assert_eq!(facts.context_window.source(), Some("src.openrouter-models"));

    assert_eq!(
        facts.stale,
        record_stale(&value, MIMO_PRO_ROUTE),
        "the result's flag is the route record's flag"
    );
    assert!(record_stale(&value, MIMO_PRO_ROUTE));
    assert!(facts.stale);
    assert!(facts.context_window.stale());
    assert!(facts.cost.stale());
}

/// S-17: this is the first pinned export whose producer marks records stale itself. A read
/// through a stale route carries the flag on the result and on the facts the route supplies, and
/// a stale fact is neither dropped nor turned Unknown because it is stale.
#[test]
fn atlas_stale_route_carries_flag() {
    let export = pinned();
    let value = pinned_value();

    // The flag is the export's own, read from the fixture before anything is resolved.
    assert!(
        record_stale(&value, LIST_ROUTE),
        "the pin marks {LIST_ROUTE} stale"
    );
    let route = export
        .route(LIST_ROUTE)
        .unwrap_or_else(|| panic!("no route `{LIST_ROUTE}`"));
    assert!(route.is_stale(), "the parsed route is stale");

    // Read through the stale route: the result is stale, and so are the facts the route supplies.
    let card = export.card(LIST_ROUTE_CARD).unwrap();
    let facts = resolve(&card, Some(&route));
    assert!(facts.stale, "a read through a stale route is stale");
    assert_eq!(facts.route_id.as_deref(), Some(LIST_ROUTE));
    assert_eq!(facts.routes.len(), 1, "{:?}", facts.routes);
    assert!(facts.routes[0].stale, "the route cost is stale");

    // The route-derived context window keeps its value and its provenance, marked stale.
    assert!(facts.context_window.stale());
    assert_eq!(facts.context_window.value(), Some(&1_048_576));
    assert_eq!(facts.context_window.source(), Some("src.models-dev-api"));

    // The cost stays Known with its value and source, marked stale -- not dropped, not Unknown.
    assert!(facts.cost.stale());
    assert_eq!(
        facts.cost.value(),
        Some(&Cost {
            input_usd_per_mtok: 0.15,
            output_usd_per_mtok: 0.6,
        })
    );
    assert_eq!(facts.cost.source(), Some("src.deepseek-pricing"));
    assert!(facts.issues.is_empty(), "{:?}", facts.issues);

    // The same read by route id, without a card, carries the flag on the cost fact too.
    let (cost, issues) = export.route_cost(LIST_ROUTE).unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert!(cost.stale, "the route cost is stale");
    assert!(cost.cost.stale());
    assert!(cost.cost.is_known());
    assert_eq!(cost.cost_basis, CostBasis::List);
}

/// S-17: the export carries `observations.role_outcomes`, and the reader ignores them without
/// error. Reading them into resolved facts is out of scope for this slice.
#[test]
fn atlas_export_with_role_outcomes_parses() {
    let value = pinned_value();

    // The raw JSON carries at least one role-outcomes entry, so this test is not vacuous.
    let records = value["records"].as_array().expect("records is a list");
    let with_role_outcomes = records
        .iter()
        .filter(|r| {
            r["observations"]["role_outcomes"]
                .as_array()
                .is_some_and(|entries| !entries.is_empty())
        })
        .count();
    assert!(
        with_role_outcomes >= 1,
        "the pin carries at least one observations.role_outcomes entry"
    );

    // The reader parses the export, and sees the same cards and routes the raw JSON states.
    let export = Export::parse(FIXTURE).expect("the export with role outcomes parses");
    let cards = records
        .iter()
        .filter(|r| r["kind"] == json!("card"))
        .count();
    let routes = records
        .iter()
        .filter(|r| r["kind"] == json!("route"))
        .count();
    assert_eq!(export.cards().len(), cards);
    assert_eq!(export.routes().len(), routes);

    // A route that carries role outcomes still resolves its facts as the export states them.
    let route = export
        .route(LIST_ROUTE)
        .expect("the route with outcomes parses");
    let (cost, issues) = export.route_cost(&route.id).unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(
        cost.cost.value(),
        Some(&Cost {
            input_usd_per_mtok: 0.15,
            output_usd_per_mtok: 0.6,
        })
    );
}

#[test]
fn atlas_lineage_from_maker_id() {
    let export = pinned();
    let expected = [
        ("deepseek-v4-flash", "deepseek"),
        ("deepseek-v4-pro", "deepseek"),
        ("deepseek-v4.1-flash", "deepseek"),
        ("glm-5.3-flash", "zhipuai"),
        ("gpt-6.1-terra", "openai"),
        ("qwen3.8-27b", "qwen"),
        ("xiaomi-mimo-v2.6-flash", "xiaomi"),
        ("xiaomi-mimo-v2.6-pro", "xiaomi"),
    ];
    for (card_id, maker) in expected {
        let facts = resolve(&export.card(card_id).unwrap(), None);
        // `lineage.maker_id` is the family: a bare slug in schema v1.4, so the fact is Known.
        assert_eq!(
            facts.lineage.maker.value().map(String::as_str),
            Some(maker),
            "{card_id}"
        );
        assert!(
            !facts.lineage.maker_free_text,
            "{card_id}: maker_id is not free text"
        );
        assert!(
            facts.lineage.maker.source().is_some(),
            "{card_id}: a Known maker carries its source"
        );
    }
    // The architecture is a separate fact; where model-atlas states none, it stays Unknown with
    // the reason, and the lineage key is unavailable rather than invented.
    for card_id in [
        "deepseek-v4-flash",
        "deepseek-v4-pro",
        "deepseek-v4.1-flash",
        "glm-5.3-flash",
        "gpt-6.1-terra",
        "xiaomi-mimo-v2.6-flash",
        "xiaomi-mimo-v2.6-pro",
    ] {
        let facts = resolve(&export.card(card_id).unwrap(), None);
        assert_eq!(facts.lineage.architecture.value(), None, "{card_id}");
        assert!(
            facts
                .lineage
                .architecture
                .reason()
                .is_some_and(|r| r.contains("architecture lineage")),
            "{card_id}: {:?}",
            facts.lineage.architecture
        );
        assert_eq!(facts.lineage.key(), None, "{card_id}");
    }
    // Where both are known, the key is "<maker_id>/<architecture>".
    let qwen = resolve(&export.card("qwen3.8-27b").unwrap(), None);
    assert_eq!(
        qwen.lineage.key().as_deref(),
        Some("qwen/Qwen3_5ForConditionalGeneration")
    );
}

#[test]
fn atlas_unpriced_route_cost_stays_unknown() {
    // A derived copy whose route carries no price at all: Unknown with its reason, never 0.0.
    let export = derived(|v| {
        let i = record_index(v, LIST_ROUTE);
        v["records"][i]["tariff"] = json!({
            "kind": "documented",
            "last_verified": "2026-11-01",
            "source": "src.deepseek-pricing",
            "unknown": "the provider's price list was not read in this slice"
        });
    });
    let (cost, issues) = export.route_cost(LIST_ROUTE).unwrap();
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(cost.cost.value(), None);
    assert!(cost
        .cost
        .reason()
        .is_some_and(|r| r.contains("price list was not read")));
    let text = serde_json::to_string(&cost.cost).unwrap();
    assert!(
        !text.contains("0.0"),
        "an unpriced route is never zero: {text}"
    );

    // An unpriced price member (the table shape of the 2026.11 exports) is the same rule.
    let export = derived(|v| {
        let i = record_index(v, LIST_ROUTE);
        v["records"][i]["tariff"]["output_usd_per_mtok"] = json!({
            "kind": "documented",
            "last_verified": "2026-11-01",
            "source": "src.deepseek-pricing",
            "unknown": "the output price was not listed for this route"
        });
    });
    let (cost, _) = export.route_cost(LIST_ROUTE).unwrap();
    assert_eq!(cost.cost.value(), None);
    assert!(cost
        .cost
        .reason()
        .is_some_and(|r| r.contains("output price was not listed")));
}

#[test]
fn atlas_card_without_route_cost_is_unknown() {
    let export = derived(|v| {
        let i = record_index(v, LIST_ROUTE);
        v["records"][i]["card"] = Value::Null;
        v["records"][i]["card_unknown"] = json!("no card for this route in the derived copy");
    });
    let facts = resolve(&export.card(LIST_ROUTE_CARD).unwrap(), None);
    assert!(facts.routes.is_empty(), "{:?}", facts.routes);
    assert_eq!(facts.cost.value(), None);
    assert_eq!(facts.cost.reason(), Some("no route in export"));
    let text = serde_json::to_string(&facts.cost).unwrap();
    assert!(
        !text.contains("0.0"),
        "an unpriced card is never zero: {text}"
    );
}

#[test]
fn atlas_stale_record_keeps_flag() {
    let export = derived(|v| {
        let i = record_index(v, "deepseek-v4-flash");
        v["records"][i]["stale"] = json!(true);
    });
    let facts = resolve(&export.card("deepseek-v4-flash").unwrap(), None);
    assert!(facts.stale, "the record is stale");
    assert!(facts.open_weight.stale());
    assert!(facts.context_window.stale());
    assert!(facts.reasoning_levels.stale());
    assert!(facts.lineage.maker.stale());
    assert!(facts.routes.iter().all(|r| r.stale));
    // ... and the resolved value itself is unchanged.
    assert_eq!(facts.open_weight.value(), Some(&true));
    // `stale: null` and an absent field both read as not stale.
    let null_stale = derived(|v| {
        let i = record_index(v, "tiel-coder-35b-a3b");
        v["records"][i]["stale"] = Value::Null;
    });
    assert!(!resolve(&null_stale.card("tiel-coder-35b-a3b").unwrap(), None).stale);
    assert!(!resolve(&pinned().card("tiel-coder-35b-a3b").unwrap(), None).stale);
}

#[test]
fn atlas_every_fact_source_resolves() {
    let export = pinned();
    assert!(!export.known_sources().is_empty());
    for card in export.cards() {
        let facts = resolve(&card, None);
        assert!(
            facts
                .issues
                .iter()
                .all(|i| i.code != "atlas_source_unresolved"),
            "{}: {:?}",
            card.id,
            facts.issues
        );
    }
    for id in [LIST_ROUTE, FREE_ROUTE, FREE_ROUTE_WITH_CARD, GLM_ROUTE] {
        let (_, issues) = export.route_cost(id).unwrap();
        assert!(
            issues.iter().all(|i| i.code != "atlas_source_unresolved"),
            "{id}: {issues:?}"
        );
    }

    // A copy citing a source id the export does not carry is an issue, not a silent Known fact.
    let export = derived(|v| {
        let i = record_index(v, "qwen3.8-27b");
        v["records"][i]["open_weight"]["source"] = json!("src.absent");
    });
    let card = export.card("qwen3.8-27b").expect("the copy holds the card");
    let facts = resolve(&card, None);
    let issue = facts
        .issues
        .iter()
        .find(|i| i.code == "atlas_source_unresolved")
        .unwrap_or_else(|| panic!("no atlas_source_unresolved issue: {:?}", facts.issues));
    assert!(issue.message.contains("qwen3.8-27b"), "{}", issue.message);
    assert!(issue.message.contains("src.absent"), "{}", issue.message);
    assert!(facts.open_weight.value().is_some());
}

#[test]
fn atlas_terra_route_resolves() {
    let export = pinned();
    let value = pinned_value();

    let card = export
        .card(TERRA_CARD)
        .unwrap_or_else(|| panic!("no card `{TERRA_CARD}`"));
    let route = export
        .route(TERRA_ROUTE)
        .unwrap_or_else(|| panic!("no route `{TERRA_ROUTE}`"));
    assert_eq!(route.card.as_deref(), Some(TERRA_CARD));

    let facts = resolve(&card, Some(&route));
    assert!(facts.issues.is_empty(), "{:?}", facts.issues);
    assert_eq!(facts.card_id, TERRA_CARD);
    assert_eq!(facts.route_id.as_deref(), Some(TERRA_ROUTE));

    assert_eq!(
        facts.cost.value(),
        Some(&Cost {
            input_usd_per_mtok: 1.0,
            output_usd_per_mtok: 5.0,
        })
    );
    let source = facts.cost.source().expect("a Known cost names its source");
    assert_eq!(source, "src.openai-gpt-6-1-terra-page");
    assert!(
        export.known_sources().contains(source),
        "{source} must resolve in the export"
    );

    assert_eq!(
        facts.lineage.maker.value().map(String::as_str),
        Some("openai")
    );
    assert!(!facts.lineage.maker_free_text);

    let route_stated = value["records"][record_index(&value, TERRA_ROUTE)]
        ["context_offered_tokens"]["value"]
        .as_u64()
        .expect("the route states a context");
    assert_eq!(facts.context_window.value(), Some(&route_stated));
    assert_eq!(facts.context_window.value(), Some(&1_050_000));
    assert_eq!(
        facts.context_window.source(),
        Some("src.openai-gpt-6-1-terra-page")
    );
    assert_eq!(facts.stale, record_stale(&value, TERRA_ROUTE));
}

const REGISTRY_EXAMPLE: &str = include_str!("../../../registry/registry.example.json");
const EXAMPLE_ATLAS_REFS: [(&str, &str); 3] = [
    ("deepseek-4.1-flash", "deepseek-v4.1-flash"),
    ("qwen-3.8-27b", "qwen3.8-27b"),
    ("glm-5.3-flash", "glm-5.3-flash"),
];

#[test]
fn registry_example_atlas_refs_name_cards_at_the_pinned_export() {
    let example: Value = serde_json::from_str(REGISTRY_EXAMPLE).expect("the example is JSON");
    let export = pinned();
    let mut seen: Vec<(String, String)> = Vec::new();
    for model in example["models"]
        .as_array()
        .expect("the example has models")
    {
        let Some(reference) = model.get("atlas_ref") else {
            continue;
        };
        let id = model["id"].as_str().expect("a model id").to_string();
        let reference = reference.as_str().expect("atlas_ref is text");
        let rest = reference
            .strip_prefix("model-atlas:")
            .unwrap_or_else(|| panic!("{id}: `{reference}` lacks the model-atlas: prefix"));
        let (card, version) = rest
            .split_once('@')
            .unwrap_or_else(|| panic!("{id}: `{reference}` lacks @"));
        assert_eq!(
            version, PINNED_VERSION,
            "{id}: atlas_ref cites an export other than the pin"
        );
        assert!(
            CARD_IDS.contains(&card) && export.card(card).is_some(),
            "{id}: the pinned export has no card `{card}`"
        );
        seen.push((id, card.to_string()));
    }
    let expected: Vec<(String, String)> = EXAMPLE_ATLAS_REFS
        .iter()
        .map(|(model, card)| (model.to_string(), card.to_string()))
        .collect();
    assert_eq!(seen, expected);
}

const LOCAL_ROUTE_JOINS: [(&str, &str, &str, &str); 3] = [
    (
        "omlx-mbp",
        "qwen3.8-27b-oq4e-mtp",
        "route.omlx-mbp.qwen3-8-27b-oq4e-mtp",
        "qwen3.8-27b",
    ),
    (
        "omlx-mini",
        "mini-qwen3.8-27b-oq4e-mtp",
        "route.omlx-mini.mini-qwen3-8-27b-oq4e-mtp",
        "qwen3.8-27b",
    ),
    (
        "ds4",
        "deepseek-v4-flash",
        "route.ds4.deepseek-v4-flash",
        "deepseek-v4-flash",
    ),
];

fn artifact_ids(value: &Value, card_id: &str) -> Vec<String> {
    let card = &value["records"][record_index(value, card_id)];
    card["artifacts"]
        .as_array()
        .map(|artifacts| {
            artifacts
                .iter()
                .filter_map(|a| a["id"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn atlas_local_route_joins_on_provider_and_wire_id() {
    let export = pinned();
    let value = pinned_value();
    let example: Value = serde_json::from_str(REGISTRY_EXAMPLE).expect("the example is JSON");
    let local_deployments: Vec<&str> = example["deployments"]
        .as_array()
        .expect("the example has deployments")
        .iter()
        .filter(|d| d["locality"] == json!("local"))
        .filter_map(|d| d["id"].as_str())
        .collect();
    assert_eq!(local_deployments, ["omlx-mbp", "omlx-mini", "ds4"]);

    for (deployment, wire, route_id, card_id) in LOCAL_ROUTE_JOINS {
        assert!(local_deployments.contains(&deployment), "{deployment}");
        let joined = export.route_for_wire(deployment, wire).map(|r| r.id);
        assert_eq!(
            joined.as_deref(),
            Some(route_id),
            "{deployment}/{wire}: exactly one route joins on provider and wire id"
        );
        let route = export
            .route(route_id)
            .unwrap_or_else(|| panic!("no route `{route_id}`"));
        assert_eq!(route.card.as_deref(), Some(card_id));
        let facts = resolve(&export.card(card_id).unwrap(), Some(&route));
        assert_eq!(facts.route_id.as_deref(), Some(route_id));
        let stated = value["records"][record_index(&value, route_id)]["context_offered_tokens"]
            ["value"]
            .as_u64()
            .expect("the route states a context");
        assert_eq!(facts.context_window.value(), Some(&stated));
        assert_eq!(
            facts.context_window.source(),
            Some("src.fleet-models-config")
        );
        assert_eq!(facts.cost.value(), None, "local serving states no price");
        assert!(facts
            .cost
            .reason()
            .is_some_and(|r| r.contains("local serving: no per-token price")));
    }

    let artifacts = artifact_ids(&value, "qwen3.8-27b");
    assert_eq!(artifacts, ["qwen3.8-27b-oq4e-mtp"]);
    assert!(
        export.route_for_wire("omlx-mini", &artifacts[0]).is_none(),
        "an artifacts[].id that is no route's wire id joins nothing"
    );
    assert!(
        export
            .route_for_wire("omlx-mbp", "mini-qwen3.8-27b-oq4e-mtp")
            .is_none(),
        "a wire id served by another deployment joins nothing"
    );
}

#[test]
fn atlas_records_the_export_marks_stale_read_stale() {
    let export = pinned();
    let value = pinned_value();

    let stale_cards: Vec<String> = export
        .cards()
        .into_iter()
        .map(|c| c.id)
        .filter(|id| record_stale(&value, id))
        .collect();
    assert_eq!(stale_cards.len(), 7, "{stale_cards:?}");
    for id in &stale_cards {
        let card = export.card(id).unwrap();
        assert!(card.is_stale(), "{id}: the parsed card is stale");
        let facts = resolve(&card, None);
        assert!(facts.stale, "{id}: the resolved read is stale");
        assert!(facts.open_weight.stale(), "{id}");
        assert!(facts.context_window.stale(), "{id}");
        assert!(facts.lineage.maker.stale(), "{id}");
    }

    let stale_routes: Vec<String> = export
        .routes()
        .into_iter()
        .map(|r| r.id)
        .filter(|id| record_stale(&value, id))
        .collect();
    assert_eq!(stale_routes.len(), 86);
    for id in &stale_routes {
        let (cost, _) = export.route_cost(id).unwrap();
        assert!(cost.stale, "{id}: the route cost is stale");
        assert!(cost.cost.stale(), "{id}");
    }

    let current_route = "route.omlx-mbp.tiel-coder-35b-a3b-oq4e-mtp";
    assert!(!record_stale(&value, current_route));
    assert!(!record_stale(&value, "tiel-coder-35b-a3b"));
    let route = export.route(current_route).unwrap();
    assert!(!route.is_stale());
    let facts = resolve(&export.card("tiel-coder-35b-a3b").unwrap(), Some(&route));
    assert!(
        !facts.stale,
        "a current card read through a current route is fresh"
    );
    assert!(!facts.context_window.stale());
    assert!(!facts.cost.stale());
}

#[test]
fn atlas_absent_is_free_is_missing_only_on_a_priced_route() {
    let export = pinned();
    let value = pinned_value();

    for (_, _, route_id, _) in LOCAL_ROUTE_JOINS {
        let record = &value["records"][record_index(&value, route_id)];
        assert!(
            record.get("is_free").is_none(),
            "{route_id}: states is_free"
        );
        let (cost, issues) = export.route_cost(route_id).unwrap();
        assert!(issues.is_empty(), "{route_id}: {issues:?}");
        assert_eq!(cost.cost_basis, CostBasis::Actual);
        assert_eq!(cost.cost.value(), None);
        assert_eq!(cost.is_free.value(), None);
        assert!(cost
            .is_free
            .reason()
            .is_some_and(|r| r.contains("states no is_free")));
    }

    let priced = derived(|v| {
        let i = record_index(v, LIST_ROUTE);
        v["records"][i]
            .as_object_mut()
            .expect("a route is an object")
            .remove("is_free");
    });
    let (cost, issues) = priced.route_cost(LIST_ROUTE).unwrap();
    assert!(cost.cost.is_known());
    assert!(
        issues
            .iter()
            .any(|i| i.code == "atlas_fact_missing" && i.message.contains("is_free")),
        "{issues:?}"
    );
}

const QWEN_LOCAL_ROUTE: &str = "route.omlx-mbp.qwen3-8-27b-oq4e-mtp";

fn registry_v3_with_routes(routes: &[(&str, &str)]) -> tier_drop_core::Registry {
    let mut v: Value = serde_json::from_str(REGISTRY_EXAMPLE).expect("the example is JSON");
    v["schema_version"] = json!("tier-drop.registry/3");
    for model in v["models"].as_array_mut().expect("models") {
        if let Some((_, route)) = routes.iter().find(|(id, _)| model["id"] == json!(id)) {
            model["atlas_route"] = json!(format!("model-atlas:{route}@{PINNED_VERSION}"));
        }
    }
    let registry: tier_drop_core::Registry = serde_json::from_value(v).expect("a registry");
    assert_eq!(tier_drop_core::validate_registry(&registry), vec![]);
    registry
}

fn codes(issues: &[tier_drop_core::Issue]) -> Vec<&str> {
    issues.iter().map(|i| i.code.as_str()).collect()
}

#[test]
fn local_route_join_lives_in_the_reader() {
    let export = pinned();
    for (deployment, wire, route_id, _) in LOCAL_ROUTE_JOINS {
        assert_eq!(
            export
                .route_for_wire(deployment, wire)
                .map(|r| r.id)
                .as_deref(),
            Some(route_id),
            "{deployment}/{wire}"
        );
    }
    let artifacts = artifact_ids(&pinned_value(), "qwen3.8-27b");
    assert_eq!(artifacts, ["qwen3.8-27b-oq4e-mtp"]);
    assert_eq!(
        export
            .route_for_wire("omlx-mini", &artifacts[0])
            .map(|r| r.id),
        None,
        "artifacts[].id is not a wire id at omlx-mini"
    );
    assert_eq!(
        export
            .route_for_wire("omlx-mbp", "mini-qwen3.8-27b-oq4e-mtp")
            .map(|r| r.id),
        None
    );
    assert_eq!(
        export
            .route_for_wire("provider.omlx-mbp", "qwen3.8-27b-oq4e-mtp")
            .map(|r| r.id),
        None,
        "the provider id is given without its provider. prefix"
    );
    let twice = derived(|v| {
        let i = record_index(v, QWEN_LOCAL_ROUTE);
        let mut copy = v["records"][i].clone();
        copy["id"] = json!("route.omlx-mbp.qwen3-8-27b-oq4e-mtp-copy");
        v["records"].as_array_mut().unwrap().push(copy);
    });
    assert!(
        twice
            .route_for_wire("omlx-mbp", "qwen3.8-27b-oq4e-mtp")
            .is_none(),
        "two routes on one provider and wire id join nothing"
    );
}

#[test]
fn route_facts_read_freshness_from_the_route_record() {
    let export = pinned();
    let registry = registry_v3_with_routes(&[
        ("qwen-3.8-27b", QWEN_LOCAL_ROUTE),
        ("deepseek-4.1-flash", LIST_ROUTE),
    ]);
    let facts = route_facts(&export, &registry).expect("both routes resolve");
    let read: Vec<(&str, &str, &str, u32)> = facts
        .iter()
        .map(|f| {
            (
                f.model_id.as_str(),
                f.route_id.as_str(),
                f.last_verified.as_str(),
                f.freshness_days,
            )
        })
        .collect();
    assert_eq!(
        read,
        vec![
            ("deepseek-4.1-flash", LIST_ROUTE, "2026-11-02", 7),
            ("qwen-3.8-27b", QWEN_LOCAL_ROUTE, "2026-12-16", 7),
        ]
    );
    let other_version = {
        let mut v: Value = serde_json::to_value(&registry).unwrap();
        for m in v["models"].as_array_mut().unwrap() {
            if m["id"] == json!("qwen-3.8-27b") {
                m["atlas_route"] = json!(format!("model-atlas:{QWEN_LOCAL_ROUTE}@2026.11.17-7"));
            }
        }
        serde_json::from_value::<tier_drop_core::Registry>(v).unwrap()
    };
    let refused = route_facts(&export, &other_version).unwrap_err();
    assert_eq!(codes(&refused), ["atlas_route_version_mismatch"]);
    let missing = registry_v3_with_routes(&[("qwen-3.8-27b", "route.omlx-mbp.no-such-route")]);
    let refused = route_facts(&export, &missing).unwrap_err();
    assert_eq!(codes(&refused), ["atlas_route_unresolved"]);
}

#[test]
fn route_without_freshness_days_is_refused() {
    let registry = registry_v3_with_routes(&[("qwen-3.8-27b", QWEN_LOCAL_ROUTE)]);
    let without = derived(|v| {
        let i = record_index(v, QWEN_LOCAL_ROUTE);
        v["records"][i]
            .as_object_mut()
            .unwrap()
            .remove("freshness_days");
    });
    let refused = route_facts(&without, &registry).unwrap_err();
    assert_eq!(codes(&refused), ["atlas_route_malformed"]);
    assert!(
        refused[0].message.contains(QWEN_LOCAL_ROUTE),
        "{}",
        refused[0].message
    );
    assert!(
        refused[0].message.contains("no freshness_days"),
        "{}",
        refused[0].message
    );
    assert!(
        refused[0].message.contains("no default is applied"),
        "{}",
        refused[0].message
    );
    for bad in [json!(null), json!("7"), json!(-1), json!(7.5)] {
        let malformed = derived(|v| {
            let i = record_index(v, QWEN_LOCAL_ROUTE);
            v["records"][i]["freshness_days"] = bad.clone();
        });
        let refused = route_facts(&malformed, &registry).unwrap_err();
        assert_eq!(codes(&refused), ["atlas_route_malformed"], "{bad}");
    }
    let undated = derived(|v| {
        let i = record_index(v, QWEN_LOCAL_ROUTE);
        v["records"][i]
            .as_object_mut()
            .unwrap()
            .remove("last_verified");
    });
    let refused = route_facts(&undated, &registry).unwrap_err();
    assert!(
        refused[0].message.contains("no last_verified"),
        "{}",
        refused[0].message
    );
}

#[test]
fn card_freshness_is_not_read() {
    let value = pinned_value();
    let card = &value["records"][record_index(&value, "qwen3.8-27b")];
    assert_eq!(card["freshness_days"], json!(30));
    let registry = registry_v3_with_routes(&[("qwen-3.8-27b", QWEN_LOCAL_ROUTE)]);
    let without = derived(|v| {
        let i = record_index(v, QWEN_LOCAL_ROUTE);
        v["records"][i]
            .as_object_mut()
            .unwrap()
            .remove("freshness_days");
    });
    assert_eq!(
        codes(&route_facts(&without, &registry).unwrap_err()),
        ["atlas_route_malformed"]
    );
    let card = &value["records"][record_index(&value, LIST_ROUTE_CARD)];
    assert_eq!(card["freshness_days"], json!(30));
    let registry = registry_v3_with_routes(&[("deepseek-4.1-flash", LIST_ROUTE)]);
    let facts = route_facts(&pinned(), &registry).unwrap();
    assert_eq!(facts[0].freshness_days, 7);
    let now = tier_drop_core::UtcInstant::parse("2026-11-20T12:00:00Z").unwrap();
    let listed = tier_drop_core::freshness::assess(
        &registry,
        &tier_drop_core::RouteFacts {
            routes: facts,
            quarantined: Vec::new(),
        },
        &tier_drop_core::Policy::default(),
        now,
    )
    .unwrap();
    assert_eq!(listed.stale.len(), 1, "{listed:?}");
    assert_eq!(listed.stale[0].route_id, LIST_ROUTE);
    assert_eq!(listed.stale[0].age_days, 18);
    assert_eq!(listed.stale[0].freshness_days, 7);
}

#[test]
fn atlas_card_mismatch_is_refused() {
    let export = pinned();
    let crossed = registry_v3_with_routes(&[("qwen-3.8-27b", LIST_ROUTE)]);
    let refused = route_facts(&export, &crossed).unwrap_err();
    assert_eq!(codes(&refused), ["atlas_card_mismatch"]);
    for part in [
        "`qwen-3.8-27b`",
        "`qwen3.8-27b`",
        LIST_ROUTE,
        "`deepseek-v4.1-flash`",
    ] {
        assert!(refused[0].message.contains(part), "{}", refused[0].message);
    }
    let cardless = registry_v3_with_routes(&[("qwen-3.8-27b", "route.omlx-mbp.btl-4-optiq-4bit")]);
    let refused = route_facts(&export, &cardless).unwrap_err();
    assert_eq!(codes(&refused), ["atlas_card_mismatch"]);
    assert!(
        refused[0].message.contains("card_unknown"),
        "{}",
        refused[0].message
    );
    let no_ref = registry_v3_with_routes(&[("jev", "route.omlx-mbp.btl-4-optiq-4bit")]);
    assert_eq!(route_facts(&export, &no_ref).unwrap().len(), 1);
}
