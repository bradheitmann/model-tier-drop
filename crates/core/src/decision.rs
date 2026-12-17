//! `decide`: the routing record for a task, with the per-tier status, ranking and winner.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

use crate::attempt::{check_floors, Attempt, FloorResult, Outcome};
use crate::candidate::Candidate;
use crate::canonical::{accepted_schema_version, seal, short_id};
use crate::disqualification::{misbound_disqualifications, Disqualification};
use crate::freshness::{assess, RouteFacts, RouteFreshness};
use crate::money::{declared, priced_first, read_cost};
use crate::plan::{in_force_ids, ladder, structural_skip, tiers_considered};
use crate::policy::Policy;
use crate::qos::qos_gate;
use crate::registry::{Issue, Registry};
use crate::task::{Review, Task};
use crate::tier::Tier;
use crate::utc::UtcInstant;

/// What happened to a tier for this task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TierStatus {
    /// An in-force disqualification exists; refs are disqualification ids.
    Disqualified,
    /// Passed over; detail gives the reason.
    Skipped,
    /// Attempts exist but none won; refs are attempt ids.
    Tried,
    /// The winner came from this tier; refs hold the winning attempt id.
    Selected,
}

/// One tier's line in the routing record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TierRecord {
    /// The tier.
    pub tier: Tier,
    /// What happened.
    pub status: TierStatus,
    /// Disqualification ids or attempt ids.
    pub refs: Vec<String>,
    /// Reason or explanation.
    pub detail: String,
}

/// The winner's score.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Score {
    /// Mean of the required-floor metrics.
    pub quality: f64,
    pub cost_micro_usd: Option<u64>,
    /// Latency in milliseconds.
    pub latency_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScoreWire {
    quality: f64,
    #[serde(default)]
    cost_usd: Option<f64>,
    #[serde(default, deserialize_with = "declared")]
    cost_micro_usd: Option<Option<u64>>,
    latency_ms: u64,
}

impl<'de> Deserialize<'de> for Score {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Score, D::Error> {
        let w = ScoreWire::deserialize(deserializer)?;
        Ok(Score {
            quality: w.quality,
            cost_micro_usd: read_cost(w.cost_micro_usd, w.cost_usd, "score")
                .map_err(serde::de::Error::custom)?,
            latency_ms: w.latency_ms,
        })
    }
}

/// The winning candidate and its evidence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Winner {
    /// What won.
    pub candidate: Candidate,
    /// The winning attempt.
    pub attempt_id: String,
    /// Its floor check.
    pub floor_result: FloorResult,
    /// Its score.
    pub score: Score,
}

/// One qualified attempt in the ranking.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RankEntry {
    /// What was tried.
    pub candidate: Candidate,
    /// The attempt.
    pub attempt_id: String,
    /// Mean of the required-floor metrics.
    pub quality: f64,
    pub cost_micro_usd: Option<u64>,
    /// Latency in milliseconds.
    pub latency_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RankEntryWire {
    candidate: Candidate,
    attempt_id: String,
    quality: f64,
    #[serde(default)]
    cost_usd: Option<f64>,
    #[serde(default, deserialize_with = "declared")]
    cost_micro_usd: Option<Option<u64>>,
    latency_ms: u64,
}

impl<'de> Deserialize<'de> for RankEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<RankEntry, D::Error> {
        let w = RankEntryWire::deserialize(deserializer)?;
        let owner = format!("ranking entry {}", w.attempt_id);
        Ok(RankEntry {
            cost_micro_usd: read_cost(w.cost_micro_usd, w.cost_usd, &owner)
                .map_err(serde::de::Error::custom)?,
            candidate: w.candidate,
            attempt_id: w.attempt_id,
            quality: w.quality,
            latency_ms: w.latency_ms,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnmeasuredEntry {
    pub candidate: Candidate,
    pub attempt_id: String,
    pub missing_metrics: Vec<String>,
    pub cost_micro_usd: Option<u64>,
    pub latency_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnmeasuredEntryWire {
    candidate: Candidate,
    attempt_id: String,
    missing_metrics: Vec<String>,
    #[serde(default)]
    cost_usd: Option<f64>,
    #[serde(default, deserialize_with = "declared")]
    cost_micro_usd: Option<Option<u64>>,
    latency_ms: u64,
}

impl<'de> Deserialize<'de> for UnmeasuredEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<UnmeasuredEntry, D::Error> {
        let w = UnmeasuredEntryWire::deserialize(deserializer)?;
        let owner = format!("unmeasured entry {}", w.attempt_id);
        Ok(UnmeasuredEntry {
            cost_micro_usd: read_cost(w.cost_micro_usd, w.cost_usd, &owner)
                .map_err(serde::de::Error::custom)?,
            candidate: w.candidate,
            attempt_id: w.attempt_id,
            missing_metrics: w.missing_metrics,
            latency_ms: w.latency_ms,
        })
    }
}

pub const ROUTING_DECISION_V1: &str = "tier-drop.routing_decision/1";
pub const ROUTING_DECISION_V2: &str = "tier-drop.routing_decision/2";
pub const ROUTING_DECISION_V3: &str = "tier-drop.routing_decision/3";
pub const ROUTING_DECISION_V4: &str = "tier-drop.routing_decision/4";
/// Schema version written on every `RoutingDecision` record.
pub const ROUTING_DECISION_SCHEMA_VERSION: &str = ROUTING_DECISION_V3;

fn default_routing_decision_schema_version() -> String {
    ROUTING_DECISION_V1.to_string()
}

fn accepted_routing_decision_version<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    accepted_schema_version(
        deserializer,
        &[
            ROUTING_DECISION_V1,
            ROUTING_DECISION_V2,
            ROUTING_DECISION_V3,
            ROUTING_DECISION_V4,
        ],
    )
}

/// The routing record left behind every task.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoutingDecision {
    /// Record schema version; defaults to `tier-drop.routing_decision/1` when omitted on input.
    #[serde(
        default = "default_routing_decision_schema_version",
        deserialize_with = "accepted_routing_decision_version"
    )]
    pub schema_version: String,
    /// `rd-` followed by 16 hex characters.
    pub decision_id: String,
    /// The task.
    pub task_id: String,
    /// Its family.
    pub family: String,
    /// The task's ladder.
    pub ladder: Vec<Tier>,
    /// Every ladder tier, then tiers skipped off the ladder.
    pub tiers: Vec<TierRecord>,
    /// The winner, or null when nothing qualified.
    pub winner: Option<Winner>,
    /// Qualified attempts, lowest ladder tier first, each tier ordered by the band rule.
    pub ranking: Vec<RankEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmeasured: Vec<UnmeasuredEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unpriced: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freshness: Option<RouteFreshness>,
    /// The task's review profile.
    pub review: Review,
    /// `record_sha256` of the policy used.
    pub policy_sha256: String,
    /// Latest attempt `recorded_at`, or the task's `created_at` when there are none.
    pub decided_at: String,
    /// SHA-256 over the canonical JSON without this field.
    #[serde(default)]
    pub record_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoutingDecisionFile {
    #[serde(
        default = "default_routing_decision_schema_version",
        deserialize_with = "accepted_routing_decision_version"
    )]
    schema_version: String,
    decision_id: String,
    task_id: String,
    family: String,
    ladder: Vec<Tier>,
    tiers: Vec<TierRecord>,
    winner: Option<Winner>,
    ranking: Vec<RankEntry>,
    #[serde(default)]
    unmeasured: Vec<UnmeasuredEntry>,
    #[serde(default)]
    unpriced: Vec<String>,
    #[serde(default)]
    freshness: Option<RouteFreshness>,
    review: Review,
    policy_sha256: String,
    decided_at: String,
    #[serde(default)]
    record_sha256: String,
}

impl<'de> Deserialize<'de> for RoutingDecision {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<RoutingDecision, D::Error> {
        let f = RoutingDecisionFile::deserialize(deserializer)?;
        match (f.schema_version.as_str(), f.freshness.is_some()) {
            (ROUTING_DECISION_V4, false) => {
                return Err(serde::de::Error::custom(format!(
                "a {ROUTING_DECISION_V4} record requires freshness; an older record carries none"
            )))
            }
            (ROUTING_DECISION_V1 | ROUTING_DECISION_V2 | ROUTING_DECISION_V3, true) => {
                return Err(serde::de::Error::custom(format!(
                    "a {} record cannot carry freshness; it belongs to {ROUTING_DECISION_V4}",
                    f.schema_version
                )))
            }
            _ => {}
        }
        Ok(RoutingDecision {
            schema_version: f.schema_version,
            decision_id: f.decision_id,
            task_id: f.task_id,
            family: f.family,
            ladder: f.ladder,
            tiers: f.tiers,
            winner: f.winner,
            ranking: f.ranking,
            unmeasured: f.unmeasured,
            unpriced: f.unpriced,
            freshness: f.freshness,
            review: f.review,
            policy_sha256: f.policy_sha256,
            decided_at: f.decided_at,
            record_sha256: f.record_sha256,
        })
    }
}

enum Standing {
    Measured(f64),
    Unmeasured(Vec<String>),
}

fn standing(task: &Task, attempt: &Attempt, policy: &Policy) -> Option<Standing> {
    if attempt.outcome != Outcome::Answered {
        return None;
    }
    let floors = check_floors(task, attempt, policy);
    if floors.failures.iter().any(|f| f.observed.is_some()) {
        return None;
    }
    if !floors.failures.is_empty() {
        return Some(Standing::Unmeasured(
            floors.failures.into_iter().map(|f| f.metric).collect(),
        ));
    }
    quality(attempt, policy).map(Standing::Measured)
}

fn quality(attempt: &Attempt, policy: &Policy) -> Option<f64> {
    if policy.required_floors.is_empty() {
        return Some(0.0);
    }
    let values: Option<Vec<f64>> = policy
        .required_floors
        .iter()
        .map(|m| attempt.metrics.get(m).copied())
        .collect();
    values.map(|v| v.iter().sum::<f64>() / v.len() as f64)
}

/// Order entries by quality band, then relative cost band, then latency.
// decision: the bands are applied repeatedly: take the best remaining quality, form its
// band (within `quality_band`), take the cheapest in that band, form its cost band (cost at
// most cheapest × (1 + cost_band)), emit that group by latency, and repeat on what remains.
// Ties fall back to quality, cost, then attempt id so the order is total and deterministic.
fn rank(mut rest: Vec<RankEntry>, policy: &Policy) -> Vec<RankEntry> {
    let tie = |a: &RankEntry, b: &RankEntry| {
        b.quality
            .total_cmp(&a.quality)
            .then(priced_first(a.cost_micro_usd).cmp(&priced_first(b.cost_micro_usd)))
            .then(a.attempt_id.cmp(&b.attempt_id))
    };
    let mut out = Vec::with_capacity(rest.len());
    while !rest.is_empty() {
        let best_q = rest.iter().map(|e| e.quality).fold(f64::MIN, f64::max);
        let in_q = |e: &RankEntry| e.quality >= best_q - policy.quality_band;
        let cheapest = rest
            .iter()
            .filter(|e| in_q(e))
            .filter_map(|e| e.cost_micro_usd)
            .min();
        let (mut group, keep): (Vec<RankEntry>, Vec<RankEntry>) = match cheapest {
            Some(cheapest) => {
                let limit = cheapest as f64 * (1.0 + policy.cost_band);
                rest.into_iter()
                    .partition(|e| in_q(e) && e.cost_micro_usd.is_some_and(|c| c as f64 <= limit))
            }
            None => rest.into_iter().partition(|e| in_q(e)),
        };
        group.sort_by(|a, b| a.latency_ms.cmp(&b.latency_ms).then_with(|| tie(a, b)));
        out.extend(group);
        rest = keep;
    }
    out
}

/// Build the task's `RoutingDecision` from its attempts and the in-force disqualifications.
///
/// `disqualifications` are honoured by family and registry date only; `expires_at` is not read.
/// The caller, which owns the clock, drops expired records first. Structural skips appear in
/// `tiers[]` as `skipped`; no `Disqualification` record is created for them.
pub fn decide(
    task: &Task,
    registry: &Registry,
    disqualifications: &[Disqualification],
    attempts: &[Attempt],
    policy: &Policy,
    routes: Option<&RouteFacts>,
    now: UtcInstant,
) -> Result<RoutingDecision, Vec<Issue>> {
    let misbound = misbound_disqualifications(disqualifications, task, registry);
    if !misbound.is_empty() {
        return Err(misbound);
    }
    let freshness = routes
        .map(|facts| assess(registry, facts, policy, now))
        .transpose()?;
    let lad = ladder(task, registry, policy);
    let gate = qos_gate(registry, task, policy);
    let resolved: Vec<Attempt> = attempts
        .iter()
        .filter(|a| a.task_id == task.task_id)
        .map(|a| a.resolved(registry))
        .collect();
    let mine: Vec<&Attempt> = resolved.iter().collect();
    // decision: an attempt's tier is its candidate's tier in the registry, falling back to
    // the tier recorded on the attempt when the model is not in the registry.
    let tier_of = |a: &Attempt| a.candidate.tier(registry).unwrap_or(a.tier);
    let considered = tiers_considered(&lad);
    let position = |t: Tier| {
        considered
            .iter()
            .position(|x| *x == t)
            .unwrap_or(usize::MAX)
    };

    // Qualified attempts grouped by tier in ladder order, each group ranked by the band rule.
    let mut measured: Vec<(Tier, RankEntry)> = Vec::new();
    let mut unmeasured: Vec<(Tier, UnmeasuredEntry)> = Vec::new();
    for a in &mine {
        match standing(task, a, policy) {
            Some(Standing::Measured(quality)) => measured.push((
                tier_of(a),
                RankEntry {
                    candidate: a.candidate.clone(),
                    attempt_id: a.attempt_id.clone(),
                    quality,
                    cost_micro_usd: a.cost_micro_usd,
                    latency_ms: a.latency_ms,
                },
            )),
            Some(Standing::Unmeasured(missing_metrics)) => unmeasured.push((
                tier_of(a),
                UnmeasuredEntry {
                    candidate: a.candidate.clone(),
                    attempt_id: a.attempt_id.clone(),
                    missing_metrics,
                    cost_micro_usd: a.cost_micro_usd,
                    latency_ms: a.latency_ms,
                },
            )),
            None => {}
        }
    }
    let mut ranking: Vec<(Tier, RankEntry)> = Vec::new();
    let mut tiers_with_qualified: Vec<Tier> = measured.iter().map(|(t, _)| *t).collect();
    tiers_with_qualified.sort_by_key(|t| (position(*t), *t));
    tiers_with_qualified.dedup();
    for tier in &tiers_with_qualified {
        let entries: Vec<RankEntry> = measured
            .iter()
            .filter(|(t, _)| t == tier)
            .map(|(_, e)| e.clone())
            .collect();
        ranking.extend(rank(entries, policy).into_iter().map(|e| (*tier, e)));
    }
    unmeasured.sort_by(|(ta, a), (tb, b)| {
        (position(*ta), *ta)
            .cmp(&(position(*tb), *tb))
            .then(priced_first(a.cost_micro_usd).cmp(&priced_first(b.cost_micro_usd)))
            .then(a.latency_ms.cmp(&b.latency_ms))
            .then(a.attempt_id.cmp(&b.attempt_id))
    });

    // decision: a tier with an in-force disqualification cannot supply the winner, even if one
    // of this task's attempts in it cleared the floors; the winner is the first ranked entry
    // in the lowest tier that is not disqualified.
    let dq_of = |t: Tier| in_force_ids(disqualifications, task, t, registry);
    let winner_entry = ranking.iter().find(|(t, _)| dq_of(*t).is_empty()).cloned();
    let winner = winner_entry.as_ref().and_then(|(_, e)| {
        mine.iter()
            .find(|a| a.attempt_id == e.attempt_id)
            .map(|a| Winner {
                candidate: e.candidate.clone(),
                attempt_id: e.attempt_id.clone(),
                floor_result: check_floors(task, a, policy),
                score: Score {
                    quality: e.quality,
                    cost_micro_usd: e.cost_micro_usd,
                    latency_ms: e.latency_ms,
                },
            })
    });
    let winner_tier = winner_entry.as_ref().map(|(t, _)| *t);

    let mut tiers = Vec::new();
    for tier in considered.iter().copied() {
        let attempt_ids: Vec<String> = mine
            .iter()
            .filter(|a| tier_of(a) == tier)
            .map(|a| a.attempt_id.clone())
            .collect();
        let dq = dq_of(tier);
        let record = if Some(tier) == winner_tier {
            TierRecord {
                tier,
                status: TierStatus::Selected,
                refs: winner.iter().map(|w| w.attempt_id.clone()).collect(),
                detail: format!(
                    "winner chosen from {} attempt(s) in this tier",
                    attempt_ids.len()
                ),
            }
        } else if !dq.is_empty() {
            TierRecord {
                tier,
                status: TierStatus::Disqualified,
                refs: dq,
                detail: "in-force disqualification for this family".to_string(),
            }
        } else if let Err((reason, detail)) = structural_skip(task, registry, &gate, tier) {
            TierRecord {
                tier,
                status: TierStatus::Skipped,
                refs: Vec::new(),
                detail: format!("{}: {detail}", reason.as_str()),
            }
        } else if !attempt_ids.is_empty() {
            TierRecord {
                tier,
                status: TierStatus::Tried,
                refs: attempt_ids,
                detail: "no attempt in this tier won".to_string(),
            }
        } else {
            // decision: an open tier with no attempts (above the winner, or never reached)
            // is reported as skipped with `not_tried`.
            TierRecord {
                tier,
                status: TierStatus::Skipped,
                refs: Vec::new(),
                detail: "not_tried: no attempt was recorded for this tier".to_string(),
            }
        };
        // Tailored off the ladder is listed only when it is structurally skipped.
        if lad.contains(&tier) || record.status == TierStatus::Skipped {
            tiers.push(record);
        }
    }

    let unpriced: Vec<String> = ranking
        .iter()
        .map(|(_, e)| (&e.attempt_id, e.cost_micro_usd))
        .chain(
            unmeasured
                .iter()
                .map(|(_, u)| (&u.attempt_id, u.cost_micro_usd)),
        )
        .filter(|(_, cost)| cost.is_none())
        .map(|(id, _)| id.clone())
        .collect();

    let mut ids: Vec<&str> = mine.iter().map(|a| a.attempt_id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    let decided_at = mine
        .iter()
        .map(|a| a.recorded_at.as_str())
        .max()
        .unwrap_or(task.created_at.as_str())
        .to_string();
    let schema_version = match freshness {
        Some(_) => ROUTING_DECISION_V4,
        None => ROUTING_DECISION_SCHEMA_VERSION,
    };
    let mut d = RoutingDecision {
        schema_version: schema_version.to_string(),
        decision_id: short_id("rd-", &format!("{}|{}", task.task_id, ids.join("|"))),
        task_id: task.task_id.clone(),
        family: task.family.clone(),
        ladder: lad,
        tiers,
        winner,
        ranking: ranking.into_iter().map(|(_, e)| e).collect(),
        unmeasured: unmeasured.into_iter().map(|(_, u)| u).collect(),
        unpriced,
        freshness,
        review: task.review.clone(),
        policy_sha256: seal(policy),
        decided_at,
        record_sha256: String::new(),
    };
    d.record_sha256 = seal(&d);
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::record_sha256;
    use crate::disqualification::DisqualificationReason;
    use crate::testutil::{
        attempt, bad, good, now, single, split_for, task_classify, task_generate,
    };

    fn scored(t: &Task, id: &str, model: &str, q: f64, cost: u64, latency: u64) -> Attempt {
        let mut a = attempt(
            t,
            id,
            single(model, "none"),
            Outcome::Answered,
            &[("quality", q), ("accuracy", q), ("completeness", q)],
        );
        a.cost_micro_usd = Some(cost);
        a.latency_ms = latency;
        a
    }

    fn order(d: &RoutingDecision) -> Vec<&str> {
        d.ranking.iter().map(|e| e.attempt_id.as_str()).collect()
    }

    #[test]
    fn decide_within_quality_band_ranks_by_cost() {
        let t = task_generate();
        let a = scored(&t, "a-dear", "glm-5.3-flash", 0.95, 10_000, 100);
        let b = scored(&t, "b-cheap", "qwen-3.8-27b", 0.94, 2_000, 900);
        let d = decide(
            &t,
            &Registry::example(),
            &[],
            &[a, b],
            &Policy::default(),
            None,
            now(),
        )
        .unwrap();
        assert_eq!(order(&d), vec!["b-cheap", "a-dear"]);
        assert_eq!(d.winner.as_ref().unwrap().attempt_id, "b-cheap");
    }

    #[test]
    fn decide_within_both_bands_ranks_by_latency() {
        let t = task_generate();
        let a = scored(&t, "a-slow", "qwen-3.8-27b", 0.95, 10_000, 900);
        let b = scored(&t, "b-fast", "glm-5.3-flash", 0.94, 10_500, 200);
        let d = decide(
            &t,
            &Registry::example(),
            &[],
            &[a, b],
            &Policy::default(),
            None,
            now(),
        )
        .unwrap();
        assert_eq!(order(&d), vec!["b-fast", "a-slow"]);
    }

    #[test]
    fn decide_outside_quality_band_higher_quality_wins_despite_cost() {
        let t = task_generate();
        let a = scored(&t, "a-best", "glm-5.3-flash", 0.99, 50_000, 900);
        let b = scored(&t, "b-cheap", "qwen-3.8-27b", 0.92, 1_000, 100);
        let d = decide(
            &t,
            &Registry::example(),
            &[],
            &[a, b],
            &Policy::default(),
            None,
            now(),
        )
        .unwrap();
        assert_eq!(order(&d), vec!["a-best", "b-cheap"]);
    }

    #[test]
    fn decide_below_floor_never_ranks_above_one_that_clears_it() {
        let t = task_generate();
        // cheaper, faster and higher on two metrics, but completeness misses the floor
        let mut below = scored(&t, "below", "qwen-3.8-27b", 0.99, 100, 10);
        below.metrics.insert("completeness".into(), 0.5);
        let clears = scored(&t, "clears", "glm-5.3-flash", 0.91, 500_000, 5000);
        let d = decide(
            &t,
            &Registry::example(),
            &[],
            &[below, clears],
            &Policy::default(),
            None,
            now(),
        )
        .unwrap();
        assert_eq!(order(&d), vec!["clears"]);
        assert_eq!(d.winner.as_ref().unwrap().attempt_id, "clears");
        assert!(d.winner.as_ref().unwrap().floor_result.passed);
    }

    #[test]
    fn decide_winner_comes_from_lowest_ladder_tier_with_a_qualified_attempt() {
        let t = task_generate();
        let cheap = scored(&t, "t3", "qwen-3.8-27b", 0.91, 10_000, 900);
        let frontier = scored(&t, "t4", "mistral-4", 0.99, 1_000, 100);
        let d = decide(
            &t,
            &Registry::example(),
            &[],
            &[frontier, cheap],
            &Policy::default(),
            None,
            now(),
        )
        .unwrap();
        let w = d.winner.as_ref().unwrap();
        assert_eq!(w.attempt_id, "t3");
        assert_eq!(w.score.latency_ms, 900);
        assert!((w.score.quality - 0.91).abs() < 1e-12);
        assert_eq!(order(&d), vec!["t3", "t4"]);
        let statuses: Vec<(Tier, TierStatus)> =
            d.tiers.iter().map(|r| (r.tier, r.status)).collect();
        assert_eq!(
            statuses,
            vec![
                (Tier::SystemOne, TierStatus::Skipped),
                (Tier::Specialised, TierStatus::Skipped),
                (Tier::CheapGeneralist, TierStatus::Selected),
                (Tier::Frontier, TierStatus::Tried),
                (Tier::Tailored, TierStatus::Skipped),
            ]
        );
        assert_eq!(d.tiers[2].refs, vec!["t3"]);
        assert!(d.tiers[0].detail.starts_with("shape_mismatch"));
    }

    #[test]
    fn decide_records_disqualified_tiers_null_winner_and_ids() {
        let t = task_generate();
        let r = Registry::example();
        let p = Policy::default();
        let failed: Vec<Attempt> = (0..5)
            .map(|i| {
                let mut a = attempt(
                    &t,
                    &format!("f{i}"),
                    single("qwen-3.8-27b", "none"),
                    Outcome::Answered,
                    bad(),
                );
                a.recorded_at = format!("2026-10-19T12:0{i}:00Z");
                a.eval_item_id = Some(format!("item-{i}"));
                a
            })
            .collect();
        let mut threshold_only = p.clone();
        threshold_only.disqualify.require_full_coverage = false;
        let dq = crate::disqualification::assess_disqualification(
            &t.family,
            Tier::CheapGeneralist,
            &failed,
            &split_for(
                &t.family,
                &["item-0", "item-1", "item-2", "item-3", "item-4"],
                &[],
            ),
            &t,
            &r,
            &r.as_of,
            &threshold_only,
        )
        .unwrap();
        assert_eq!(dq.reason, DisqualificationReason::FloorsNotMet);
        let d = decide(&t, &r, std::slice::from_ref(&dq), &failed, &p, None, now()).unwrap();
        assert!(d.winner.is_none());
        assert!(d.ranking.is_empty());
        assert!(d.tiers.iter().all(|x| x.status != TierStatus::Selected));
        let tier3 = d
            .tiers
            .iter()
            .find(|x| x.tier == Tier::CheapGeneralist)
            .unwrap();
        assert_eq!(tier3.status, TierStatus::Disqualified);
        assert_eq!(tier3.refs, vec![dq.disqualification_id.clone()]);
        assert_eq!(d.decided_at, "2026-10-19T12:04:00Z");
        assert!(d.decision_id.starts_with("rd-") && d.decision_id.len() == 19);
        assert_eq!(
            d.policy_sha256,
            record_sha256(&serde_json::to_value(&p).unwrap())
        );
        assert_eq!(
            d.record_sha256,
            record_sha256(&serde_json::to_value(&d).unwrap())
        );
        assert_eq!(d.review, Review::Strict);
        // a passing attempt in a disqualified tier does not win
        let mut ok = attempt(
            &t,
            "ok",
            single("glm-5.3-flash", "none"),
            Outcome::Answered,
            good(),
        );
        ok.cost_micro_usd = Some(1_000);
        let d = decide(&t, &r, std::slice::from_ref(&dq), &[ok], &p, None, now()).unwrap();
        assert!(d.winner.is_none());
    }

    #[test]
    fn decide_without_attempts_uses_created_at_and_is_deterministic() {
        let t = task_classify();
        let r = Registry::example();
        let p = Policy::default();
        let d = decide(&t, &r, &[], &[], &p, None, now()).unwrap();
        assert_eq!(d.decided_at, t.created_at);
        assert!(d.winner.is_none());
        assert_eq!(d.ladder, Tier::ladder_default());
        assert_eq!(d, decide(&t, &r, &[], &[], &p, None, now()).unwrap());
    }

    #[test]
    fn decide_record_carries_schema_version_inside_the_hash() {
        let t = task_generate();
        let a = scored(&t, "a1", "qwen-3.8-27b", 0.95, 1_000, 100);
        let d = decide(
            &t,
            &Registry::example(),
            &[],
            &[a],
            &Policy::default(),
            None,
            now(),
        )
        .unwrap();
        assert_eq!(d.schema_version, "tier-drop.routing_decision/3");
        let mut v = serde_json::to_value(&d).unwrap();
        assert_eq!(v["schema_version"], "tier-drop.routing_decision/3");
        assert_eq!(d.record_sha256, record_sha256(&v));
        v["schema_version"] = serde_json::json!("other");
        assert_ne!(d.record_sha256, record_sha256(&v));
    }

    fn missing(t: &Task, id: &str, model: &str, metrics: &[(&str, f64)]) -> Attempt {
        let mut a = attempt(t, id, single(model, "none"), Outcome::Answered, metrics);
        a.cost_micro_usd = Some(100);
        a.latency_ms = 10;
        a
    }

    #[test]
    fn decide_unmeasured_attempt_ranks_after_every_measured_one_and_never_scores_zero() {
        let t = task_generate();
        let measured_t3 = scored(&t, "m-t3", "qwen-3.8-27b", 0.91, 10_000, 900);
        let measured_t4 = scored(&t, "m-t4", "mistral-4", 0.92, 20_000, 900);
        let unmeasured_t3 = missing(
            &t,
            "u-t3",
            "glm-5.3-flash",
            &[("quality", 0.99), ("accuracy", 0.99)],
        );
        let unmeasured_t4 = missing(&t, "u-t4", "mistral-4", &[("quality", 0.99)]);
        let failed_and_missing = missing(
            &t,
            "f-t3",
            "glm-5.3-flash",
            &[("quality", 0.99), ("accuracy", 0.1)],
        );
        let d = decide(
            &t,
            &Registry::example(),
            &[],
            &[
                unmeasured_t4,
                failed_and_missing,
                measured_t4,
                unmeasured_t3,
                measured_t3,
            ],
            &Policy::default(),
            None,
            now(),
        )
        .unwrap();
        assert_eq!(order(&d), vec!["m-t3", "m-t4"]);
        let listed: Vec<(&str, Vec<&str>)> = d
            .unmeasured
            .iter()
            .map(|u| {
                (
                    u.attempt_id.as_str(),
                    u.missing_metrics.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            listed,
            vec![
                ("u-t3", vec!["completeness"]),
                ("u-t4", vec!["accuracy", "completeness"]),
            ]
        );
        let full_order: Vec<&str> = d
            .ranking
            .iter()
            .map(|e| e.attempt_id.as_str())
            .chain(d.unmeasured.iter().map(|u| u.attempt_id.as_str()))
            .collect();
        assert_eq!(full_order, vec!["m-t3", "m-t4", "u-t3", "u-t4"]);
        assert_eq!(d.winner.as_ref().unwrap().attempt_id, "m-t3");
        assert!(d.ranking.iter().all(|e| e.quality > 0.0));
        let v = serde_json::to_value(&d).unwrap();
        assert_eq!(v["unmeasured"][0]["attempt_id"], "u-t3");
        assert_eq!(
            v["unmeasured"][0]["missing_metrics"],
            serde_json::json!(["completeness"])
        );
        assert!(v["unmeasured"][0].get("quality").is_none());
        assert_eq!(d.record_sha256, record_sha256(&v));
    }

    #[test]
    fn decide_unmeasured_alone_never_wins() {
        let t = task_generate();
        let u = missing(
            &t,
            "u-only",
            "qwen-3.8-27b",
            &[("quality", 1.0), ("accuracy", 1.0)],
        );
        let d = decide(
            &t,
            &Registry::example(),
            &[],
            &[u],
            &Policy::default(),
            None,
            now(),
        )
        .unwrap();
        assert!(d.winner.is_none());
        assert!(d.ranking.is_empty());
        assert_eq!(d.unmeasured.len(), 1);
        assert_eq!(d.unmeasured[0].missing_metrics, vec!["completeness"]);
    }

    const ROUTING_DECISION_V1_WRITTEN_BEFORE_S22: &str = r#"{"decided_at":"2026-10-19T10:04:00Z","decision_id":"rd-0b0ec3829c360d96","family":"ticket.priority","ladder":["system_one","specialised","cheap_generalist","frontier"],"policy_sha256":"7f90ec4ef2b551d91b871a3ea41bb3e586158de67c11b9454c3c9912a0dd5976","ranking":[],"record_sha256":"00f4417fbe86d524bc5629292b00e320264e0653135ff445a7e3437dc3f7eba9","review":"strict","schema_version":"tier-drop.routing_decision/1","task_id":"ticket-4711","tiers":[{"detail":"in-force disqualification for this family","refs":["dq-ee013a5c5115529b"],"status":"disqualified","tier":"system_one"},{"detail":"no_provisioned_candidates: no specialised model serves shape `classify` for family `ticket.priority`","refs":[],"status":"skipped","tier":"specialised"},{"detail":"not_tried: no attempt was recorded for this tier","refs":[],"status":"skipped","tier":"cheap_generalist"},{"detail":"no_qos_qualified_candidates: glm-5.3 on zai: rights_forbid_remote (deployment `zai` is remote and send_remote is false); qwen-3.8-max on alibaba: rights_forbid_remote (deployment `alibaba` is remote and send_remote is false); mistral-4 on mistral: rights_forbid_remote (deployment `mistral` is remote and send_remote is false); kimi-k3 on moonshot: rights_forbid_remote (deployment `moonshot` is remote and send_remote is false); opus-5.5 on anthropic: rights_forbid_remote (deployment `anthropic` is remote and send_remote is false); gpt-6.1-sol on openai: rights_forbid_remote (deployment `openai` is remote and send_remote is false)","refs":[],"status":"skipped","tier":"frontier"},{"detail":"no_provisioned_candidates: no tailored model serves shape `classify` for family `ticket.priority`","refs":[],"status":"skipped","tier":"tailored"}],"winner":null}"#;

    #[test]
    fn decide_v1_record_already_written_still_parses() {
        let v: serde_json::Value =
            serde_json::from_str(ROUTING_DECISION_V1_WRITTEN_BEFORE_S22).unwrap();
        assert_eq!(record_sha256(&v), v["record_sha256"]);
        let d: RoutingDecision = serde_json::from_value(v.clone()).expect("a /1 record parses");
        assert_eq!(d.schema_version, "tier-drop.routing_decision/1");
        assert!(d.unmeasured.is_empty());
        assert_eq!(serde_json::to_value(&d).unwrap(), v);
        let mut unversioned = v.clone();
        unversioned
            .as_object_mut()
            .unwrap()
            .remove("schema_version");
        let d: RoutingDecision = serde_json::from_value(unversioned).unwrap();
        assert_eq!(d.schema_version, "tier-drop.routing_decision/1");
        let mut newer = v;
        newer["schema_version"] = serde_json::json!("tier-drop.routing_decision/4");
        let e = serde_json::from_value::<RoutingDecision>(newer).unwrap_err();
        assert!(
            e.to_string().contains("tier-drop.routing_decision/4"),
            "{e}"
        );
    }
}
