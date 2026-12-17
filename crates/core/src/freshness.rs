use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::policy::Policy;
use crate::registry::{Issue, Registry};
use crate::utc::{utc_day, UtcInstant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteFact {
    pub model_id: String,
    pub route_id: String,
    pub last_verified: String,
    pub freshness_days: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuarantineReason {
    NeverQualified,
    Drift,
    Stale,
}

impl QuarantineReason {
    pub fn as_str(self) -> &'static str {
        match self {
            QuarantineReason::NeverQualified => "never_qualified",
            QuarantineReason::Drift => "drift",
            QuarantineReason::Stale => "stale",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quarantine {
    pub route_key: String,
    pub provider_id: String,
    pub wire_id: String,
    pub question_id: String,
    pub route_id: Option<String>,
    pub reason: QuarantineReason,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RouteFacts {
    pub routes: Vec<RouteFact>,
    pub quarantined: Vec<Quarantine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StaleRoute {
    pub model_id: String,
    pub route_id: String,
    pub last_verified: String,
    pub freshness_days: u32,
    pub age_days: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnknownReason {
    NoAtlasRoute,
    RouteFactMissing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnknownRoute {
    pub model_id: String,
    pub route_id: Option<String>,
    pub reason: UnknownReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuarantinedRoute {
    pub route_key: String,
    pub provider_id: String,
    pub wire_id: String,
    pub question_id: String,
    pub route_id: Option<String>,
    pub model_ids: Vec<String>,
    pub reason: QuarantineReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RouteFreshness {
    pub now: String,
    pub stale: Vec<StaleRoute>,
    pub unknown: Vec<UnknownRoute>,
    pub quarantined: Vec<QuarantinedRoute>,
}

fn issue(code: &str, message: String) -> Issue {
    Issue {
        code: code.to_string(),
        message,
    }
}

pub fn age_days(last_verified_day: i64, now: UtcInstant) -> i64 {
    now.day() - last_verified_day
}

pub fn is_stale(last_verified_day: i64, freshness_days: u32, now: UtcInstant) -> bool {
    age_days(last_verified_day, now) > i64::from(freshness_days)
}

pub fn assess(
    registry: &Registry,
    facts: &RouteFacts,
    policy: &Policy,
    now: UtcInstant,
) -> Result<RouteFreshness, Vec<Issue>> {
    let mut issues = Vec::new();
    let mut stale = Vec::new();
    let mut unknown = Vec::new();
    for model in registry
        .models
        .iter()
        .filter(|m| !m.is_deterministic_tool())
    {
        let Some(route_id) = model.atlas_route_id() else {
            unknown.push(UnknownRoute {
                model_id: model.id.clone(),
                route_id: None,
                reason: UnknownReason::NoAtlasRoute,
            });
            continue;
        };
        let Some(fact) = facts.routes.iter().find(|f| f.model_id == model.id) else {
            unknown.push(UnknownRoute {
                model_id: model.id.clone(),
                route_id: Some(route_id.to_string()),
                reason: UnknownReason::RouteFactMissing,
            });
            continue;
        };
        if fact.route_id != route_id {
            issues.push(issue(
                "route_fact_misbound",
                format!(
                    "model `{}` names atlas route `{route_id}`, but the route fact supplied for it is `{}`",
                    model.id, fact.route_id
                ),
            ));
            continue;
        }
        let verified = match utc_day(&fact.last_verified) {
            Ok(day) => day,
            Err(why) => {
                issues.push(issue(
                    "route_fact_malformed",
                    format!(
                        "route `{}` of model `{}` has last_verified {why}",
                        fact.route_id, model.id
                    ),
                ));
                continue;
            }
        };
        if is_stale(verified, fact.freshness_days, now) {
            stale.push(StaleRoute {
                model_id: model.id.clone(),
                route_id: fact.route_id.clone(),
                last_verified: fact.last_verified.clone(),
                freshness_days: fact.freshness_days,
                age_days: age_days(verified, now),
            });
        }
    }
    if policy.freshness().reject_stale {
        issues.extend(stale.iter().map(|s| {
            issue(
                "route_stale",
                format!(
                    "model `{}` routes through `{}`, last verified {}; on {} it is {} days old and its freshness_days is {}; freshness.reject_stale is true, so the stale route is refused",
                    s.model_id,
                    s.route_id,
                    s.last_verified,
                    now.date(),
                    s.age_days,
                    s.freshness_days
                ),
            )
        }));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let quarantined = facts
        .quarantined
        .iter()
        .map(|q| QuarantinedRoute {
            route_key: q.route_key.clone(),
            provider_id: q.provider_id.clone(),
            wire_id: q.wire_id.clone(),
            question_id: q.question_id.clone(),
            route_id: q.route_id.clone(),
            model_ids: registry
                .models
                .iter()
                .filter(|m| q.route_id.is_some() && m.atlas_route_id() == q.route_id.as_deref())
                .map(|m| m.id.clone())
                .collect(),
            reason: q.reason,
        })
        .collect();
    Ok(RouteFreshness {
        now: now.to_string(),
        stale,
        unknown,
        quarantined,
    })
}
