use serde::Deserialize;
use serde_json::Value;

use tier_drop_core::freshness::Quarantine;
use tier_drop_core::{Issue, QuarantineReason, UtcInstant};

use crate::atlas::Export;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CanaryState {
    Qualified,
    Quarantined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CanaryOutcome {
    Pass,
    Drift,
    Stale,
    Inconclusive,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusRow {
    route_key: String,
    state: CanaryState,
    #[serde(rename = "streak")]
    _streak: u64,
    quarantine_reason: Option<QuarantineReason>,
    #[serde(rename = "outcome")]
    _outcome: CanaryOutcome,
    now: String,
}

fn issue(message: String) -> Issue {
    Issue {
        code: "canary_status_malformed".to_string(),
        message,
    }
}

fn route_identity(route_key: &str) -> Result<(String, String, String), String> {
    let key: Value = serde_json::from_str(route_key).map_err(|e| {
        format!("route_key is not the canonical JSON of a decision-evidence group: {e}")
    })?;
    let text = |pointer: &str| {
        key.pointer(pointer)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("route_key has no text at {pointer}"))
    };
    Ok((
        text("/identity/route/provider_id")?,
        text("/identity/route/wire_id")?,
        text("/question_id")?,
    ))
}

pub fn quarantined(text: &str, export: Option<&Export>) -> Result<Vec<Quarantine>, Vec<Issue>> {
    let rows: Vec<StatusRow> = serde_json::from_str(text).map_err(|e| {
        vec![issue(format!(
            "expected the JSON array that `mister-clean canary status --json` prints: {e}"
        ))]
    })?;
    let mut issues = Vec::new();
    let mut out = Vec::new();
    for (index, row) in rows.into_iter().enumerate() {
        let at = |what: String| issue(format!("row {index}: {what}"));
        if let Err(why) = UtcInstant::parse(&row.now) {
            issues.push(at(why));
        }
        let (provider_id, wire_id, question_id) = match route_identity(&row.route_key) {
            Ok(identity) => identity,
            Err(why) => {
                issues.push(at(why));
                continue;
            }
        };
        match (row.state, row.quarantine_reason) {
            (CanaryState::Quarantined, Some(reason)) => out.push(Quarantine {
                route_id: export
                    .and_then(|e| e.route_for_wire(&provider_id, &wire_id))
                    .map(|r| r.id),
                route_key: row.route_key,
                provider_id,
                wire_id,
                question_id,
                reason,
            }),
            (CanaryState::Quarantined, None) => issues.push(at(format!(
                "route {provider_id}/{wire_id} is quarantined with no quarantine_reason"
            ))),
            (CanaryState::Qualified, Some(reason)) => issues.push(at(format!(
                "route {provider_id}/{wire_id} is qualified yet names quarantine_reason `{}`",
                reason.as_str()
            ))),
            (CanaryState::Qualified, None) => {}
        }
    }
    if issues.is_empty() {
        Ok(out)
    } else {
        Err(issues)
    }
}
