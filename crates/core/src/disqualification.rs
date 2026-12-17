//! Disqualification of a tier for a task family, on recorded evidence or a structural reason.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::attempt::{check_floors, Attempt, JudgeKind};
use crate::canonical::{accepted_schema_version, seal, short_id};
use crate::eval::EvalSplit;
use crate::plan::{fitting_models, structural_skip, tier_offer, SkipReason};
use crate::policy::{Confidence, Policy};
use crate::qos::{qos_gate, ExclusionReason};
use crate::registry::{Issue, Registry};
use crate::task::Task;
use crate::tier::Tier;

/// Why a tier was disqualified for a family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DisqualificationReason {
    /// Tier 1 cannot serve the family's non-decision shape.
    ShapeMismatch,
    /// No model in the tier serves the family.
    NoProvisionedCandidates,
    /// No fitting model in the tier passes the QoS gate.
    NoQosQualifiedCandidates,
    /// Every fitting model is remote and the rights forbid sending remotely.
    RightsForbidRemote,
    /// Recorded attempts fail the floors at or above the policy threshold.
    FloorsNotMet,
    /// An operator disqualified the tier by hand.
    Operator,
}

pub const DISQUALIFICATION_V1: &str = "tier-drop.disqualification/1";
pub const DISQUALIFICATION_V2: &str = "tier-drop.disqualification/2";
/// Schema version written on every `Disqualification` record.
pub const DISQUALIFICATION_SCHEMA_VERSION: &str = DISQUALIFICATION_V2;

fn default_disqualification_schema_version() -> String {
    DISQUALIFICATION_V1.to_string()
}

fn accepted_disqualification_version<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    accepted_schema_version(deserializer, &[DISQUALIFICATION_V1, DISQUALIFICATION_V2])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JudgeKindTally {
    pub deterministic: u64,
    pub model: u64,
    pub human: u64,
}

impl JudgeKindTally {
    fn count(&mut self, kind: JudgeKind) {
        match kind {
            JudgeKind::Deterministic => self.deterministic += 1,
            JudgeKind::Model => self.model += 1,
            JudgeKind::Human => self.human += 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HeldOutPassRate {
    pub n: u64,
    pub passes: u64,
    pub point_estimate: f64,
    pub lower_bound: f64,
    pub upper_bound: f64,
    pub confidence: Confidence,
    pub judge_kinds: JudgeKindTally,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WilsonInterval {
    pub lower: f64,
    pub upper: f64,
}

pub fn wilson_interval(passes: u64, n: u64, confidence: Confidence) -> Option<WilsonInterval> {
    if n == 0 || passes > n {
        return None;
    }
    let n = n as f64;
    let p = passes as f64 / n;
    let z = confidence.z();
    let z2 = z * z;
    let denominator = 1.0 + z2 / n;
    let centre = (p + z2 / (2.0 * n)) / denominator;
    let half_width = (z / denominator) * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt();
    Some(WilsonInterval {
        lower: (centre - half_width).max(0.0),
        upper: (centre + half_width).min(1.0),
    })
}

/// A recorded disqualification of (family, tier), bound to the registry date it was decided under.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Disqualification {
    /// Record schema version; defaults to `tier-drop.disqualification/1` when omitted on input.
    #[serde(
        default = "default_disqualification_schema_version",
        deserialize_with = "accepted_disqualification_version"
    )]
    pub schema_version: String,
    /// `dq-` followed by 16 hex characters.
    pub disqualification_id: String,
    /// The task family (activity).
    pub family: String,
    /// The tier disqualified.
    pub tier: Tier,
    /// Why.
    pub reason: DisqualificationReason,
    /// Attempt ids or eval run ids.
    pub evidence: Vec<String>,
    /// Readable specifics.
    pub detail: String,
    /// The registry `as_of` this was decided under; a newer registry invalidates it.
    pub registry_as_of: String,
    /// RFC 3339 UTC time, taken from the evidence (the engine has no clock).
    pub decided_at: String,
    /// Expiry time, or null for none. The engine has no clock and never reads this field: the
    /// caller that owns the clock (the CLI) drops expired records before passing them in.
    pub expires_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_out: Option<HeldOutPassRate>,
    /// SHA-256 over the canonical JSON without this field.
    #[serde(default)]
    pub record_sha256: String,
}

impl Disqualification {
    /// In force when the family matches and `registry_as_of >= registry_as_of_now` (YYYY-MM-DD
    /// string order). `expires_at` is not checked here; the caller filters expired records first.
    pub fn is_in_force(&self, family: &str, registry_as_of_now: &str) -> bool {
        self.family == family && self.registry_as_of.as_str() >= registry_as_of_now
    }

    pub fn binding_issues(&self, task: &Task, registry: &Registry) -> Vec<Issue> {
        let mut issues = Vec::new();
        if self.family != task.family {
            issues.push(Issue {
                code: "disqualification_misbound".to_string(),
                message: format!(
                    "disqualification {} has family `{}`; the task {} it is used with has family `{}`",
                    self.disqualification_id, self.family, task.task_id, task.family
                ),
            });
        }
        if self.registry_as_of != registry.as_of {
            issues.push(Issue {
                code: "disqualification_misbound".to_string(),
                message: format!(
                    "disqualification {} has registry_as_of `{}`; the registry it is used with has as_of `{}`",
                    self.disqualification_id, self.registry_as_of, registry.as_of
                ),
            });
        }
        issues
    }

    fn sealed(mut self) -> Self {
        self.record_sha256 = seal(&self);
        self
    }
}

/// A `floors_not_met` disqualification of (family, tier), or None.
// decision: the contract signature has no registry, but the candidate list cannot be built
// without one, so `registry` is an added parameter. `registry_as_of` stays separate so the
// caller states which registry date the record binds to.
#[allow(clippy::too_many_arguments)]
pub fn assess_disqualification(
    family: &str,
    tier: Tier,
    attempts: &[Attempt],
    split: &EvalSplit,
    task: &Task,
    registry: &Registry,
    registry_as_of: &str,
    policy: &Policy,
) -> Option<Disqualification> {
    let counted: Vec<&Attempt> = attempts
        .iter()
        .filter(|a| a.family == family && a.tier == tier)
        .filter(|a| {
            a.eval_item_id
                .as_deref()
                .is_some_and(|item| split.holds_out(family, item))
        })
        .collect();
    if policy.disqualify.require_full_coverage {
        let gate = qos_gate(registry, task, policy);
        // decision: a structurally skipped tier offers nothing, so coverage is vacuously
        // complete and only the threshold decides.
        let covered = tier_offer(task, registry, &gate, tier, policy)
            .iter()
            .all(|c| counted.iter().any(|a| &a.candidate == c));
        if !covered {
            return None;
        }
    }
    let n = counted.len() as u64;
    if n == 0 || n < policy.disqualify.min_attempts {
        return None;
    }
    let passes = counted
        .iter()
        .filter(|a| check_floors(task, a, policy).passed)
        .count() as u64;
    let confidence = policy.disqualify.confidence();
    let interval = wilson_interval(passes, n, confidence)?;
    if interval.upper > policy.disqualify.max_pass_rate {
        return None;
    }
    let mut judge_kinds = JudgeKindTally::default();
    for a in &counted {
        judge_kinds.count(a.judge.kind);
    }
    let point_estimate = passes as f64 / n as f64;
    let mut evidence: Vec<String> = counted.iter().map(|a| a.attempt_id.clone()).collect();
    evidence.sort();
    evidence.dedup();
    // decision: id material is family, tier and the sorted attempt ids joined with `|`.
    let material = format!("{family}|{}|{}", tier.as_str(), evidence.join("|"));
    let decided_at = counted
        .iter()
        .map(|a| a.recorded_at.as_str())
        .max()
        .unwrap_or_default()
        .to_string();
    Some(
        Disqualification {
            schema_version: DISQUALIFICATION_SCHEMA_VERSION.to_string(),
            disqualification_id: short_id("dq-", &material),
            family: family.to_string(),
            tier,
            reason: DisqualificationReason::FloorsNotMet,
            evidence,
            detail: format!(
                "{passes} of {n} held-out attempts passed the floors (pass rate {point_estimate:.4}, Wilson {} interval [{:.4}, {:.4}]; upper bound <= max {})",
                f64::from(confidence),
                interval.lower,
                interval.upper,
                policy.disqualify.max_pass_rate
            ),
            registry_as_of: registry_as_of.to_string(),
            decided_at,
            expires_at: None,
            held_out: Some(HeldOutPassRate {
                n,
                passes,
                point_estimate,
                lower_bound: interval.lower,
                upper_bound: interval.upper,
                confidence,
                judge_kinds,
            }),
            record_sha256: String::new(),
        }
        .sealed(),
    )
}

pub fn misbound_disqualifications(
    disqualifications: &[Disqualification],
    task: &Task,
    registry: &Registry,
) -> Vec<Issue> {
    disqualifications
        .iter()
        .filter(|d| d.family == task.family && d.registry_as_of > registry.as_of)
        .flat_map(|d| d.binding_issues(task, registry))
        .collect()
}

/// A disqualification for a tier that is structurally unusable for the task's family
/// (shape mismatch, nothing provisioned, nothing QoS-qualified, or rights forbid every remote model).
// decision: not in the contract's function list; added to cover R-14's "or when a structural
// reason applies". Evidence is empty, `decided_at` is the task's `created_at`.
pub fn structural_disqualification(
    task: &Task,
    tier: Tier,
    registry: &Registry,
    policy: &Policy,
) -> Option<Disqualification> {
    let gate = qos_gate(registry, task, policy);
    let (skip, detail) = structural_skip(task, registry, &gate, tier).err()?;
    let reason = match skip {
        SkipReason::ShapeMismatch => DisqualificationReason::ShapeMismatch,
        SkipReason::NoProvisionedCandidates => DisqualificationReason::NoProvisionedCandidates,
        SkipReason::NoQosQualifiedCandidates => {
            let all_rights = fitting_models(task, registry, tier).into_iter().all(|m| {
                gate.exclusion(&m.id).map(|e| e.reason) == Some(ExclusionReason::RightsForbidRemote)
            });
            if all_rights {
                DisqualificationReason::RightsForbidRemote
            } else {
                DisqualificationReason::NoQosQualifiedCandidates
            }
        }
        SkipReason::Disqualified => return None,
    };
    let reason_name = serde_json::to_value(reason)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    let material = format!("{}|{}|{reason_name}", task.family, tier.as_str());
    Some(
        Disqualification {
            schema_version: DISQUALIFICATION_SCHEMA_VERSION.to_string(),
            disqualification_id: short_id("dq-", &material),
            family: task.family.clone(),
            tier,
            reason,
            evidence: Vec::new(),
            detail,
            registry_as_of: registry.as_of.clone(),
            decided_at: task.created_at.clone(),
            expires_at: None,
            held_out: None,
            record_sha256: String::new(),
        }
        .sealed(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attempt::{JudgeKind, Outcome};
    use crate::candidate::Candidate;
    use crate::canonical::record_sha256;
    use crate::eval::EvalSplit;
    use crate::policy::Confidence;
    use crate::testutil::{attempt, bad, good, single, split_for, task_generate};

    /// The default policy with coverage switched off: the threshold alone decides.
    fn threshold_only() -> Policy {
        let mut p = Policy::default();
        p.disqualify.require_full_coverage = false;
        p
    }

    fn assess_on(
        attempts: &[Attempt],
        split: &EvalSplit,
        policy: &Policy,
    ) -> Option<Disqualification> {
        let t = task_generate();
        assess_disqualification(
            &t.family,
            Tier::CheapGeneralist,
            attempts,
            split,
            &t,
            &Registry::example(),
            "2026-10-19",
            policy,
        )
    }

    fn holding_out_every_item(attempts: &[Attempt]) -> EvalSplit {
        let ids: Vec<&str> = attempts
            .iter()
            .filter_map(|a| a.eval_item_id.as_deref())
            .collect();
        split_for(&task_generate().family, &ids, &[])
    }

    fn assess(attempts: &[Attempt], policy: &Policy) -> Option<Disqualification> {
        assess_on(attempts, &holding_out_every_item(attempts), policy)
    }

    fn failing(n: usize) -> Vec<Attempt> {
        let t = task_generate();
        (0..n)
            .map(|i| {
                let mut a = attempt(
                    &t,
                    &format!("att-{i}"),
                    single("qwen-3.8-27b", "none"),
                    Outcome::Answered,
                    bad(),
                );
                a.recorded_at = format!("2026-10-19T11:0{i}:00Z");
                a.eval_item_id = Some(format!("item-{i}"));
                a
            })
            .collect()
    }

    fn on_items(mut attempts: Vec<Attempt>, prefix: &str) -> Vec<Attempt> {
        for (i, a) in attempts.iter_mut().enumerate() {
            a.attempt_id = format!("{prefix}-att-{i}");
            a.eval_item_id = Some(format!("{prefix}-{i}"));
        }
        attempts
    }

    fn passing(mut a: Attempt) -> Attempt {
        a.metrics = good().iter().map(|(k, v)| ((*k).to_string(), *v)).collect();
        a
    }

    /// The tier-3 offer for the generate task: six singles, then panel, cascade and draft.
    fn tier3_offer() -> Vec<Candidate> {
        let t = task_generate();
        let r = Registry::example();
        let p = Policy::default();
        let offer = tier_offer(&t, &r, &qos_gate(&r, &t, &p), Tier::CheapGeneralist, &p);
        assert_eq!(offer.len(), 9);
        assert_eq!(offer.iter().filter(|c| c.is_single()).count(), 6);
        offer
    }

    /// One failing attempt per candidate.
    fn failing_for(candidates: &[Candidate]) -> Vec<Attempt> {
        let t = task_generate();
        candidates
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut a = attempt(&t, &format!("cov-{i}"), c.clone(), Outcome::Answered, bad());
                a.eval_item_id = Some(format!("cov-item-{i}"));
                a
            })
            .collect()
    }

    #[test]
    fn disqualify_four_failures_with_min_five_yields_none() {
        assert!(assess(&failing(4), &threshold_only()).is_none());
    }

    #[test]
    fn disqualify_five_failures_yield_floors_not_met_with_five_ids() {
        let a = failing(5);
        let d = assess(&a, &threshold_only()).expect("disqualified");
        assert_eq!(d.reason, DisqualificationReason::FloorsNotMet);
        assert_eq!(
            d.evidence,
            vec!["att-0", "att-1", "att-2", "att-3", "att-4"]
        );
        assert_eq!(d.registry_as_of, "2026-10-19");
        assert_eq!(d.expires_at, None);
        assert_eq!(d.decided_at, "2026-10-19T11:04:00Z");
        assert!(d.disqualification_id.starts_with("dq-"));
        assert_eq!(d.disqualification_id.len(), 19);
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(d.record_sha256, record_sha256(&v));
        let mut rev = a.clone();
        rev.reverse();
        let d2 = assess(&rev, &threshold_only()).unwrap();
        assert_eq!(d2.disqualification_id, d.disqualification_id);
    }

    #[test]
    fn disqualify_pass_rate_above_threshold_and_other_tiers_or_families_do_not_count() {
        let p = threshold_only();
        let mut a = failing(5);
        for x in a.iter_mut().take(3) {
            x.metrics = good().iter().map(|(k, v)| ((*k).to_string(), *v)).collect();
        }
        assert!(assess(&a, &p).is_none());
        let mut b = failing(5);
        b[0].family = "other".into();
        b[1].tier = Tier::Frontier;
        assert!(assess(&b, &p).is_none());
        let mut c = failing(5);
        for x in c.iter_mut() {
            x.metrics = good().iter().map(|(k, v)| ((*k).to_string(), *v)).collect();
            x.outcome = Outcome::Abstained;
        }
        assert!(assess(&c, &p).is_some());
    }

    #[test]
    fn disqualify_holdout_only_training_side_or_unsplit_attempts_never_count() {
        let p = threshold_only();
        let family = task_generate().family;
        let train = on_items(failing(5), "train");
        let train_ids: Vec<String> = train
            .iter()
            .filter_map(|a| a.eval_item_id.clone())
            .collect();
        let train_refs: Vec<&str> = train_ids.iter().map(String::as_str).collect();
        let split = split_for(&family, &["held-0", "held-1"], &train_refs);
        assert!(assess_on(&train, &split, &p).is_none());

        let mut unsplit = failing(5);
        for a in unsplit.iter_mut() {
            a.eval_item_id = None;
        }
        assert!(assess_on(&unsplit, &split, &p).is_none());

        let absent = on_items(failing(5), "absent");
        assert!(assess_on(&absent, &split, &p).is_none());

        let held = on_items(failing(4), "held");
        let held_ids: Vec<String> = held.iter().filter_map(|a| a.eval_item_id.clone()).collect();
        let held_refs: Vec<&str> = held_ids.iter().map(String::as_str).collect();
        let split = split_for(&family, &held_refs, &train_refs);
        let mixed: Vec<Attempt> = held.iter().chain(train.iter()).cloned().collect();
        assert!(assess_on(&mixed, &split, &p).is_none());

        let more_held = on_items(failing(5), "held");
        let mut with_passing_train = more_held.clone();
        with_passing_train.extend(train.iter().cloned().map(passing));
        let d = assess_on(
            &with_passing_train,
            &split_for(
                &family,
                &["held-0", "held-1", "held-2", "held-3", "held-4"],
                &train_refs,
            ),
            &p,
        )
        .expect("five held-out failures disqualify");
        assert_eq!(
            d.evidence,
            vec![
                "held-att-0",
                "held-att-1",
                "held-att-2",
                "held-att-3",
                "held-att-4"
            ]
        );
        assert_eq!(d.held_out.as_ref().unwrap().n, 5);

        let other_family = split_for(
            "another.family",
            &["held-0", "held-1", "held-2", "held-3", "held-4"],
            &[],
        );
        assert!(assess_on(&more_held, &other_family, &p).is_none());
    }

    #[test]
    fn disqualify_holdout_only_full_coverage_counts_held_out_attempts_only() {
        let offer = tier3_offer();
        let a = failing_for(&offer);
        let all_ids: Vec<String> = a.iter().filter_map(|x| x.eval_item_id.clone()).collect();
        let (first, rest) = all_ids.split_first().unwrap();
        let rest_refs: Vec<&str> = rest.iter().map(String::as_str).collect();
        let first_on_train = split_for(&task_generate().family, &rest_refs, &[first.as_str()]);
        assert!(rest.len() as u64 >= Policy::default().disqualify.min_attempts);
        assert!(assess_on(&a, &first_on_train, &Policy::default()).is_none());
        let d = assess(&a, &Policy::default()).expect("disqualified");
        assert_eq!(d.evidence.len(), 9);
    }

    #[test]
    fn disqualify_coverage_threshold_met_but_one_single_untried_yields_none() {
        let mut offer = tier3_offer();
        let dropped = offer.remove(1);
        assert!(dropped.is_single());
        let a = failing_for(&offer);
        assert!(a.len() as u64 >= Policy::default().disqualify.min_attempts);
        assert!(assess(&a, &Policy::default()).is_none());
    }

    #[test]
    fn disqualify_coverage_all_candidates_tried_and_threshold_met_yields_some() {
        let offer = tier3_offer();
        let a = failing_for(&offer);
        let d = assess(&a, &Policy::default()).expect("disqualified");
        assert_eq!(d.reason, DisqualificationReason::FloorsNotMet);
        assert_eq!(d.evidence.len(), 9);
        let without_panel: Vec<Candidate> = offer
            .into_iter()
            .filter(|c| !matches!(c, Candidate::Panel { .. }))
            .collect();
        assert!(assess(&failing_for(&without_panel), &Policy::default()).is_none());
    }

    #[test]
    fn disqualify_coverage_switched_off_restores_threshold_only() {
        let mut offer = tier3_offer();
        offer.remove(1);
        let a = failing_for(&offer);
        assert!(assess(&a, &Policy::default()).is_none());
        let d = assess(&a, &threshold_only()).expect("disqualified");
        assert_eq!(d.evidence.len(), 8);
    }

    #[test]
    fn wilson_interval_at_0_95_equals_reference_values() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let zero = wilson_interval(0, 5, Confidence::P95).unwrap();
        assert!(close(zero.lower, 0.0), "{zero:?}");
        assert!(close(zero.upper, 0.434_482_464_783_174_8), "{zero:?}");
        let one = wilson_interval(1, 5, Confidence::P95).unwrap();
        assert!(close(one.lower, 0.036_224_108_632_430_17), "{one:?}");
        assert!(close(one.upper, 0.624_465_370_237_474_7), "{one:?}");
        let all = wilson_interval(5, 5, Confidence::P95).unwrap();
        assert!(close(all.lower, 0.565_517_535_216_825_2), "{all:?}");
        assert!(close(all.upper, 1.0), "{all:?}");
        let ninety = wilson_interval(1, 5, Confidence::P90).unwrap();
        assert!(close(ninety.lower, 0.045_962_453_880_603_97), "{ninety:?}");
        assert!(close(ninety.upper, 0.564_707_446_578_456_8), "{ninety:?}");
        let ninety_nine = wilson_interval(1, 5, Confidence::P99).unwrap();
        assert!(
            close(ninety_nine.lower, 0.023_933_662_850_888_1),
            "{ninety_nine:?}"
        );
        assert!(
            close(ninety_nine.upper, 0.718_221_329_765_317_4),
            "{ninety_nine:?}"
        );
        assert!(wilson_interval(0, 0, Confidence::P95).is_none());
        assert!(wilson_interval(6, 5, Confidence::P95).is_none());
    }

    #[test]
    fn wilson_interval_record_states_n_passes_estimate_bounds_and_confidence() {
        let mut a = failing(5);
        a[0] = passing(a[0].clone());
        let mut p = threshold_only();
        p.disqualify.max_pass_rate = 0.7;
        let d = assess(&a, &p).expect("upper bound 0.6245 <= 0.7");
        let h = d
            .held_out
            .as_ref()
            .expect("a floors_not_met record states its interval");
        assert_eq!(h.n, 5);
        assert_eq!(h.passes, 1);
        assert!((h.point_estimate - 0.2).abs() < 1e-12);
        assert!((h.lower_bound - 0.036_224_108_632_430_17).abs() < 1e-9);
        assert!((h.upper_bound - 0.624_465_370_237_474_7).abs() < 1e-9);
        assert_eq!(h.confidence, Confidence::P95);
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(d.schema_version, "tier-drop.disqualification/2");
        assert_eq!(v["held_out"]["n"], 5);
        assert_eq!(v["held_out"]["passes"], 1);
        assert_eq!(v["held_out"]["confidence"], 0.95);
        assert!(v["held_out"]["lower_bound"].is_f64());
        assert!(v["held_out"]["upper_bound"].is_f64());
        assert!(v["held_out"]["point_estimate"].is_f64());
        assert_eq!(d.record_sha256, record_sha256(&v));
    }

    #[test]
    fn disqualify_decides_on_the_upper_bound_not_the_point_estimate() {
        let p = threshold_only();
        assert_eq!(p.disqualify.max_pass_rate, 0.5);
        assert_eq!(p.disqualify.min_attempts, 5);
        assert!(assess(&failing(5), &p).is_some());
        let mut one_of_five = failing(5);
        one_of_five[2] = passing(one_of_five[2].clone());
        assert!(assess(&one_of_five, &p).is_none());
        let mut at_bound = threshold_only();
        at_bound.disqualify.max_pass_rate = wilson_interval(0, 5, Confidence::P95).unwrap().upper;
        assert!(assess(&failing(5), &at_bound).is_some());
        at_bound.disqualify.max_pass_rate -= 1e-6;
        assert!(assess(&failing(5), &at_bound).is_none());
    }

    #[test]
    fn disqualify_record_tallies_judge_kinds_of_counted_attempts() {
        let family = task_generate().family;
        let mut held = failing(5);
        let kinds = [
            JudgeKind::Deterministic,
            JudgeKind::Model,
            JudgeKind::Human,
            JudgeKind::Model,
            JudgeKind::Deterministic,
        ];
        for (a, k) in held.iter_mut().zip(kinds) {
            a.judge.kind = k;
        }
        let mut train = on_items(failing(3), "train");
        for a in train.iter_mut() {
            a.judge.kind = JudgeKind::Human;
        }
        let split = split_for(
            &family,
            &["item-0", "item-1", "item-2", "item-3", "item-4"],
            &["train-0", "train-1", "train-2"],
        );
        let all: Vec<Attempt> = held.into_iter().chain(train).collect();
        let d = assess_on(&all, &split, &threshold_only()).unwrap();
        let tally = d.held_out.as_ref().unwrap().judge_kinds;
        assert_eq!(
            tally,
            JudgeKindTally {
                deterministic: 2,
                model: 2,
                human: 1
            }
        );
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(
            v["held_out"]["judge_kinds"],
            serde_json::json!({ "deterministic": 2, "model": 2, "human": 1 })
        );
    }

    const DISQUALIFICATION_V1_WRITTEN_BEFORE_S22: &str = r#"{"decided_at":"2026-10-19T10:04:00Z","detail":"0 of 5 attempts passed the floors (pass rate 0.0000 <= max 0.5)","disqualification_id":"dq-ee013a5c5115529b","evidence":["old-0","old-1","old-2","old-3","old-4"],"expires_at":null,"family":"ticket.priority","reason":"floors_not_met","record_sha256":"d10be10c166f9d9ffc4412b7c15c23ec8184f5dffcb6491b053754d65da41e2d","registry_as_of":"2026-10-19","schema_version":"tier-drop.disqualification/1","tier":"system_one"}"#;

    #[test]
    fn disqualification_v1_record_already_written_still_parses_and_keeps_its_hash() {
        let v: serde_json::Value =
            serde_json::from_str(DISQUALIFICATION_V1_WRITTEN_BEFORE_S22).unwrap();
        assert_eq!(record_sha256(&v), v["record_sha256"]);
        let d: Disqualification = serde_json::from_value(v.clone()).expect("a /1 record parses");
        assert_eq!(d.schema_version, "tier-drop.disqualification/1");
        assert_eq!(d.held_out, None);
        assert_eq!(d.reason, DisqualificationReason::FloorsNotMet);
        assert_eq!(serde_json::to_value(&d).unwrap(), v);
        let mut unversioned = v.clone();
        unversioned
            .as_object_mut()
            .unwrap()
            .remove("schema_version");
        let d: Disqualification = serde_json::from_value(unversioned).unwrap();
        assert_eq!(d.schema_version, "tier-drop.disqualification/1");
        let mut newer = v.clone();
        newer["schema_version"] = serde_json::json!("tier-drop.disqualification/3");
        let e = serde_json::from_value::<Disqualification>(newer).unwrap_err();
        assert!(
            e.to_string().contains("tier-drop.disqualification/3"),
            "{e}"
        );
    }

    #[test]
    fn disqualify_in_force_rule_binds_registry_as_of_not_expiry() {
        let t = task_generate();
        let d = assess(&failing(5), &threshold_only()).unwrap();
        assert!(d.is_in_force(&t.family, "2026-10-19"));
        assert!(!d.is_in_force(&t.family, "2026-11-01"));
        assert!(!d.is_in_force("other", "2026-10-19"));
        let mut e = d.clone();
        e.expires_at = Some("2026-01-01T00:00:00Z".into());
        assert!(e.is_in_force(&t.family, "2026-10-19"));
    }

    #[test]
    fn disqualify_structural_reasons() {
        let r = Registry::example();
        let p = Policy::default();
        let t = task_generate();
        let d = structural_disqualification(&t, Tier::SystemOne, &r, &p).unwrap();
        assert_eq!(d.reason, DisqualificationReason::ShapeMismatch);
        let d = structural_disqualification(&t, Tier::Specialised, &r, &p).unwrap();
        assert_eq!(d.reason, DisqualificationReason::NoProvisionedCandidates);
        assert!(structural_disqualification(&t, Tier::CheapGeneralist, &r, &p).is_none());
        let mut local_only = t.clone();
        local_only.rights.send_remote = false;
        let d = structural_disqualification(&local_only, Tier::Frontier, &r, &p).unwrap();
        assert_eq!(d.reason, DisqualificationReason::RightsForbidRemote);
        assert_eq!(d.registry_as_of, r.as_of);
        assert_eq!(d.held_out, None);
    }

    #[test]
    fn disqualify_record_carries_schema_version_inside_the_hash() {
        let t = task_generate();
        let d = assess(&failing(5), &threshold_only()).unwrap();
        assert_eq!(d.schema_version, "tier-drop.disqualification/2");
        let mut v = serde_json::to_value(&d).unwrap();
        assert_eq!(v["schema_version"], "tier-drop.disqualification/2");
        assert_eq!(d.record_sha256, record_sha256(&v));
        v["schema_version"] = serde_json::json!("tier-drop.disqualification/1");
        assert_ne!(d.record_sha256, record_sha256(&v));
        let s = structural_disqualification(
            &t,
            Tier::SystemOne,
            &Registry::example(),
            &Policy::default(),
        )
        .unwrap();
        assert_eq!(s.schema_version, DISQUALIFICATION_SCHEMA_VERSION);
    }
}
