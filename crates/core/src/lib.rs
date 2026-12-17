//! tier-drop-core: the routing and evidence engine for tier-drop model routing.
//!
//! The library plans which model candidates to try for a task, gates them on
//! QoS, checks quality floors, assesses disqualification of a tier for a task
//! family, decides the winner, splits held-out sets by source family and
//! filters dataset rows by rights. It never calls a model and never touches the
//! filesystem, the clock or the network: ids, timestamps and `as_of` dates are
//! plain strings supplied by the caller.
//!
//! Judges, auditors and finishers for compositions come from [`Tier::next_up`]: system_one to
//! specialised to cheap_generalist to frontier, and tailored to frontier; frontier has none, so
//! it offers no compositions.
//!
//! Structural skips (`shape_mismatch`, `no_provisioned_candidates`,
//! `no_qos_qualified_candidates`) and `disqualified` are reported in the plan's `skipped` list
//! and as `skipped` or `disqualified` entries in `decide`'s `tiers[]`. `plan_next` and `decide`
//! never create `Disqualification` records for them; only `assess_disqualification` (on recorded
//! evidence) produces one in the normal flow. `structural_disqualification` is a separate helper
//! for a caller that chooses to record a structural reason itself.
//!
//! Disqualifications passed in are treated as in force by family and registry date only. The
//! engine has no clock, so the caller (the CLI) drops expired records before passing them in.

pub mod adjacent;
pub mod attempt;
pub mod candidate;
pub mod canonical;
pub mod decision;
pub mod decision_evidence;
pub mod disqualification;
pub mod eval;
pub mod execution_tier;
pub mod freshness;
pub mod money;
pub mod plan;
pub mod policy;
pub mod qos;
pub mod registry;
pub mod rights;
pub mod route;
pub mod task;
pub mod tier;
pub mod utc;

#[cfg(test)]
mod testutil;

use std::collections::BTreeMap;

pub use adjacent::ADJACENT_MOVES_SCHEMA_VERSION;
pub use adjacent::{
    adjacent, AdjacentMoves, FromModel, Move, MoveKind, PassedOver, PassedOverReason,
};
pub use attempt::{
    check_floors, validate_attempt, Attempt, CostBasis, FloorFailure, FloorResult, Judge,
    JudgeKind, Outcome, Tokens,
};
pub use attempt::{ATTEMPT_SCHEMA_VERSION, ATTEMPT_V1, ATTEMPT_V2};
pub use candidate::{Candidate, ModelRef};
pub use canonical::{canonical_json, record_sha256, sha256_hex};
pub use decision::ROUTING_DECISION_SCHEMA_VERSION;
pub use decision::{
    decide, RankEntry, RoutingDecision, Score, TierRecord, TierStatus, UnmeasuredEntry, Winner,
};
pub use decision_evidence::{DECISION_EVIDENCE_SCHEMA_VERSION, DECISION_EVIDENCE_V1};
pub use disqualification::DISQUALIFICATION_SCHEMA_VERSION;
pub use disqualification::{
    assess_disqualification, misbound_disqualifications, structural_disqualification,
    wilson_interval, Disqualification, DisqualificationReason, HeldOutPassRate, JudgeKindTally,
    WilsonInterval,
};
pub use eval::{
    split_holdout, summarise_eval, EvalItem, EvalRun, EvalSplit, Oracle, Split, SplitItem,
};
pub use eval::{EVAL_RUN_SCHEMA_VERSION, EVAL_SPLIT_SCHEMA_VERSION};
pub use execution_tier::{ExecutionTier, ModelKind};
pub use freshness::{
    QuarantineReason, QuarantinedRoute, RouteFact, RouteFacts, RouteFreshness, StaleRoute,
    UnknownReason, UnknownRoute,
};
pub use money::micro_usd_from_usd;
pub use plan::{ladder, plan_next, Plan, SkipReason, SkippedTier};
pub use policy::{
    CascadePolicy, Confidence, DisqualifyPolicy, FreshnessPolicy, HoldoutPolicy, PanelPolicy,
    Policy, ThresholdBasis, ThresholdSource,
};
pub use qos::{qos_gate, ExclusionReason, QosExclusion, QosGateResult};
pub use registry::{
    validate_registry, Cost, Deployment, EmbeddingModel, Issue, Locality, Model, QosObserved,
    Registry, Speed,
};
pub use rights::{dataset_filter, Purpose, Rights};
pub use task::TASK_SCHEMA_VERSION;
pub use task::{validate_task, Floor, QosRequirement, Review, Task, TaskShape};
pub use tier::Tier;
pub use utc::UtcInstant;

/// JSON Schemas for every record type, keyed by the names the CLI `schemas` command accepts.
pub fn schemas() -> BTreeMap<&'static str, schemars::Schema> {
    let mut out = BTreeMap::new();
    out.insert("registry", schemars::schema_for!(Registry));
    out.insert("policy", schemars::schema_for!(Policy));
    out.insert("task", schemars::schema_for!(Task));
    out.insert("attempt", schemars::schema_for!(Attempt));
    out.insert("disqualification", schemars::schema_for!(Disqualification));
    out.insert("routing_decision", schemars::schema_for!(RoutingDecision));
    out.insert("eval_item", schemars::schema_for!(EvalItem));
    out.insert("eval_split", schemars::schema_for!(EvalSplit));
    out.insert("eval_run", schemars::schema_for!(EvalRun));
    out.insert("plan", schemars::schema_for!(Plan));
    out.insert("adjacent_moves", schemars::schema_for!(AdjacentMoves));
    out
}

pub fn all_schemas() -> BTreeMap<&'static str, schemars::Schema> {
    let mut out = schemas();
    out.insert("route", schemars::schema_for!(route::Route));
    out.insert("route_record", schemars::schema_for!(route::RouteRecord));
    out.insert(
        "route_inputs",
        schemars::schema_for!(route::PreDispatchInputs),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemas_cover_all_eleven_names_with_type_titles() {
        let s = schemas();
        let names: Vec<&str> = s.keys().copied().collect();
        assert_eq!(
            names,
            vec![
                "adjacent_moves",
                "attempt",
                "disqualification",
                "eval_item",
                "eval_run",
                "eval_split",
                "plan",
                "policy",
                "registry",
                "routing_decision",
                "task"
            ]
        );
        assert_eq!(names.len(), 11);
        let title = s["routing_decision"]
            .as_value()
            .get("title")
            .and_then(|t| t.as_str());
        assert_eq!(title, Some("RoutingDecision"));
        let adjacent = s["adjacent_moves"]
            .as_value()
            .get("title")
            .and_then(|t| t.as_str());
        assert_eq!(adjacent, Some("AdjacentMoves"));
    }

    #[test]
    fn all_schemas_are_the_eleven_plus_route_route_record_and_route_inputs() {
        let all = all_schemas();
        let mut expected: Vec<&str> = schemas().keys().copied().collect();
        expected.extend(["route", "route_record", "route_inputs"]);
        expected.sort_unstable();
        assert_eq!(all.keys().copied().collect::<Vec<_>>(), expected);
        assert_eq!(all.len(), 14);
        let title = |name: &str| {
            all[name]
                .as_value()
                .get("title")
                .and_then(|t| t.as_str())
                .map(str::to_string)
        };
        assert_eq!(title("route").as_deref(), Some("Route"));
        assert_eq!(title("route_record").as_deref(), Some("RouteRecord"));
        assert_eq!(title("route_inputs").as_deref(), Some("PreDispatchInputs"));
    }
}
