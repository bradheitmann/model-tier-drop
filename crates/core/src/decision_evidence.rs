use std::cmp::Ordering;
use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::canonical::sha256_hex;
use crate::registry::{Issue, Model};

pub const DECISION_EVIDENCE_V1: &str = "mister-clean.decision-evidence/1";
pub const DECISION_EVIDENCE_SCHEMA_VERSION: &str = DECISION_EVIDENCE_V1;
pub const RECORD_DECIMAL_PLACES: usize = 8;
const ATLAS_PREFIX: &str = "model-atlas:";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
pub struct Decimal(String);

impl Decimal {
    pub fn parse(text: &str, max_places: Option<usize>) -> Result<Decimal, String> {
        let (whole, fraction) = match text.split_once('.') {
            Some((w, f)) => (w, Some(f)),
            None => (text, None),
        };
        let whole_ok = whole == "0"
            || (!whole.is_empty()
                && !whole.starts_with('0')
                && whole.bytes().all(|b| b.is_ascii_digit()));
        let fraction_ok = fraction.is_none_or(|f| {
            !f.is_empty()
                && f.bytes().all(|b| b.is_ascii_digit())
                && max_places.is_none_or(|max| f.len() <= max)
        });
        if whole_ok && fraction_ok {
            Ok(Decimal(text.to_string()))
        } else {
            let places = max_places
                .map(|max| format!("at most {max} places"))
                .unwrap_or_else(|| "any number of places".to_string());
            Err(format!(
                "`{text}` is not a plain decimal string (digits, no leading zero, {places}, no exponent or sign)"
            ))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn parts(&self) -> (&str, &str) {
        let (whole, fraction) = self.0.split_once('.').unwrap_or((self.0.as_str(), ""));
        (whole, fraction.trim_end_matches('0'))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Decimal) -> Ordering {
        let (lw, lf) = self.parts();
        let (rw, rf) = other.parts();
        lw.len()
            .cmp(&rw.len())
            .then_with(|| lw.cmp(rw))
            .then_with(|| lf.cmp(rf))
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Decimal) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Decimal) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Decimal {}

impl TryFrom<String> for Decimal {
    type Error = String;

    fn try_from(text: String) -> Result<Decimal, String> {
        Decimal::parse(&text, None)
    }
}

impl From<Decimal> for String {
    fn from(d: Decimal) -> String {
        d.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
pub struct Fraction(Decimal);

impl Fraction {
    pub fn decimal(&self) -> &Decimal {
        &self.0
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl TryFrom<String> for Fraction {
    type Error = String;

    fn try_from(text: String) -> Result<Fraction, String> {
        let d = Decimal::parse(&text, None)?;
        let one = Decimal("1".to_string());
        if d > one {
            Err(format!(
                "`{text}` is above 1; a floor is a fraction from 0 to 1"
            ))
        } else {
            Ok(Fraction(d))
        }
    }
}

impl From<Fraction> for String {
    fn from(f: Fraction) -> String {
        f.0 .0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    Dev,
    Test,
    SealedHoldout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scoring {
    TrainedHead,
    OptionScoring,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aggregate {
    pub line: usize,
    pub model_card: Option<String>,
    pub provider_id: String,
    pub question_id: String,
    pub split: Split,
    pub scoring: Option<Scoring>,
    pub coverage: Decimal,
    pub wilson_95: [Option<Decimal>; 2],
    pub brier: Option<Decimal>,
    pub log_loss: Option<Decimal>,
    pub ece: Option<Decimal>,
    pub simulated: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionEvidence {
    pub sha256: String,
    pub aggregates: Vec<Aggregate>,
}

#[derive(Deserialize)]
struct AggregateWire {
    group: GroupWire,
    coverage: String,
    wilson_95: Vec<Option<String>>,
    brier: Option<String>,
    log_loss: Option<String>,
    ece: Option<EceWire>,
    population: PopulationWire,
}

#[derive(Deserialize)]
struct GroupWire {
    identity: IdentityWire,
    scoring: Option<Scoring>,
    question_id: String,
    split: Split,
}

#[derive(Deserialize)]
struct IdentityWire {
    model: Option<String>,
    route: RouteWire,
}

#[derive(Deserialize)]
struct RouteWire {
    provider_id: String,
}

#[derive(Deserialize)]
struct EceWire {
    value: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PopulationWire {
    #[serde(rename = "native")]
    _native: u64,
    #[serde(rename = "logprobs")]
    _logprobs: u64,
    #[serde(rename = "generated")]
    _generated: u64,
    simulated: u64,
}

pub fn atlas_card(reference: &str) -> Option<&str> {
    reference
        .strip_prefix(ATLAS_PREFIX)
        .and_then(|rest| rest.split_once('@'))
        .filter(|(card, version)| {
            !card.is_empty()
                && !version.is_empty()
                && !version.contains('@')
                && !card.contains(char::is_whitespace)
                && !version.contains(char::is_whitespace)
        })
        .map(|(card, _)| card)
}

fn invalid(line: usize, message: String) -> Issue {
    Issue {
        code: "invalid_decision_evidence".to_string(),
        message: format!("decision evidence line {line}: {message}"),
    }
}

fn record_decimal(line: usize, key: &str, text: &str) -> Result<Decimal, Issue> {
    Decimal::parse(text, Some(RECORD_DECIMAL_PLACES))
        .map_err(|e| invalid(line, format!("`{key}`: {e}")))
}

fn record_decimal_opt(
    line: usize,
    key: &str,
    text: Option<&str>,
) -> Result<Option<Decimal>, Issue> {
    text.map(|t| record_decimal(line, key, t)).transpose()
}

fn aggregate_of(line: usize, value: Value) -> Result<Aggregate, Vec<Issue>> {
    let wire: AggregateWire =
        serde_json::from_value(value).map_err(|e| vec![invalid(line, e.to_string())])?;
    let mut issues = Vec::new();
    let model_card = match wire.group.identity.model.as_deref() {
        None => None,
        Some(reference) => match atlas_card(reference) {
            Some(card) => Some(card.to_string()),
            None => {
                issues.push(invalid(
                    line,
                    format!("`group.identity.model` is `{reference}`; expected model-atlas:<card>@<export_version> or null"),
                ));
                None
            }
        },
    };
    let mut take = |r: Result<Option<Decimal>, Issue>| match r {
        Ok(d) => d,
        Err(issue) => {
            issues.push(issue);
            None
        }
    };
    let coverage = take(record_decimal(line, "coverage", &wire.coverage).map(Some));
    let brier = take(record_decimal_opt(line, "brier", wire.brier.as_deref()));
    let log_loss = take(record_decimal_opt(
        line,
        "log_loss",
        wire.log_loss.as_deref(),
    ));
    let ece = take(record_decimal_opt(
        line,
        "ece.value",
        wire.ece.as_ref().map(|e| e.value.as_str()),
    ));
    let wilson: Vec<Option<Decimal>> = wire
        .wilson_95
        .iter()
        .map(|w| take(record_decimal_opt(line, "wilson_95", w.as_deref())))
        .collect();
    if wilson.len() != 2 {
        issues.push(invalid(
            line,
            format!(
                "`wilson_95` has {} entries; expected exactly 2",
                wilson.len()
            ),
        ));
    }
    match (coverage, issues.is_empty(), wilson.as_slice()) {
        (Some(coverage), true, [lo, hi]) => Ok(Aggregate {
            line,
            model_card,
            provider_id: wire.group.identity.route.provider_id,
            question_id: wire.group.question_id,
            split: wire.group.split,
            scoring: wire.group.scoring,
            coverage,
            wilson_95: [lo.clone(), hi.clone()],
            brier,
            log_loss,
            ece,
            simulated: wire.population.simulated,
        }),
        _ => Err(issues),
    }
}

impl DecisionEvidence {
    pub fn from_jsonl(bytes: &[u8]) -> Result<DecisionEvidence, Vec<Issue>> {
        let text = std::str::from_utf8(bytes).map_err(|e| {
            vec![Issue {
                code: "invalid_decision_evidence".to_string(),
                message: format!("decision evidence is not UTF-8: {e}"),
            }]
        })?;
        let mut issues = Vec::new();
        let mut aggregates = Vec::new();
        for (index, raw) in text.split_terminator('\n').enumerate() {
            let line = index + 1;
            let value: Value = match serde_json::from_str(raw) {
                Ok(v) => v,
                Err(e) => {
                    issues.push(invalid(line, format!("not a JSON object: {e}")));
                    continue;
                }
            };
            let schema = value.get("schema").and_then(Value::as_str);
            if schema != Some(DECISION_EVIDENCE_V1) {
                issues.push(Issue {
                    code: "decision_evidence_version_unsupported".to_string(),
                    message: format!(
                        "decision evidence line {line}: schema {} is not accepted; this build reads {DECISION_EVIDENCE_V1}; a newer version needs a newer tier-drop",
                        schema.map_or_else(|| "(missing)".to_string(), |s| format!("`{s}`"))
                    ),
                });
                continue;
            }
            match value.get("record").and_then(Value::as_str) {
                Some("aggregate") => match aggregate_of(line, value) {
                    Ok(a) => aggregates.push(a),
                    Err(mut found) => issues.append(&mut found),
                },
                Some("decision") => {}
                other => issues.push(invalid(
                    line,
                    format!("`record` is {other:?}; expected \"decision\" or \"aggregate\""),
                )),
            }
        }
        if issues.is_empty() {
            Ok(DecisionEvidence {
                sha256: sha256_hex(bytes),
                aggregates,
            })
        } else {
            Err(issues)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NotQualified {
    NoModelCard,
    NoRegistryModel,
    SplitNotSealedHoldout,
    OptionScoring,
    ScoringNotNative,
    SimulatedPopulation,
    NoAccuracyLowerBound,
    AccuracyLowerBelowFloor,
    CoverageBelowFloor,
}

impl NotQualified {
    pub fn as_str(self) -> &'static str {
        match self {
            NotQualified::NoModelCard => "no_model_card",
            NotQualified::NoRegistryModel => "no_registry_model",
            NotQualified::SplitNotSealedHoldout => "split_not_sealed_holdout",
            NotQualified::OptionScoring => "option_scoring",
            NotQualified::ScoringNotNative => "scoring_not_native",
            NotQualified::SimulatedPopulation => "simulated_population",
            NotQualified::NoAccuracyLowerBound => "no_accuracy_lower_bound",
            NotQualified::AccuracyLowerBelowFloor => "accuracy_lower_below_floor",
            NotQualified::CoverageBelowFloor => "coverage_below_floor",
        }
    }

    fn excludes_from_counting(self) -> bool {
        match self {
            NotQualified::NoModelCard
            | NotQualified::NoRegistryModel
            | NotQualified::SplitNotSealedHoldout
            | NotQualified::OptionScoring
            | NotQualified::ScoringNotNative
            | NotQualified::SimulatedPopulation => true,
            NotQualified::NoAccuracyLowerBound
            | NotQualified::AccuracyLowerBelowFloor
            | NotQualified::CoverageBelowFloor => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConsideredAggregate {
    pub model_id: Option<String>,
    pub question_id: String,
    pub split: Split,
    pub scoring: Option<Scoring>,
    pub wilson_95: [Option<Decimal>; 2],
    pub coverage: Decimal,
    pub brier: Option<Decimal>,
    pub log_loss: Option<Decimal>,
    pub ece: Option<Decimal>,
    pub qualified: bool,
    pub why_not: Vec<NotQualified>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecisionEvidencePolicy {
    pub required: bool,
    pub min_accuracy_lower: Fraction,
    pub min_coverage: Fraction,
    pub question_for_family: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unqualified {
    pub model_id: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assessment {
    pub considered: Vec<ConsideredAggregate>,
    pub unqualified: Vec<Unqualified>,
}

fn joins(aggregate: &Aggregate, model: &Model) -> bool {
    let model_card = model.atlas_ref.as_deref().and_then(atlas_card);
    aggregate.provider_id == model.deployment_id
        && aggregate.model_card.is_some()
        && aggregate.model_card.as_deref() == model_card
}

fn counting_reasons(aggregate: &Aggregate, policy: &DecisionEvidencePolicy) -> Vec<NotQualified> {
    let mut why = Vec::new();
    match aggregate.split {
        Split::SealedHoldout => {}
        Split::Dev | Split::Test => why.push(NotQualified::SplitNotSealedHoldout),
    }
    match aggregate.scoring {
        Some(Scoring::TrainedHead) => {}
        Some(Scoring::OptionScoring) => why.push(NotQualified::OptionScoring),
        None => why.push(NotQualified::ScoringNotNative),
    }
    if aggregate.simulated > 0 {
        why.push(NotQualified::SimulatedPopulation);
    }
    match &aggregate.wilson_95[0] {
        None => why.push(NotQualified::NoAccuracyLowerBound),
        Some(lower) if lower < policy.min_accuracy_lower.decimal() => {
            why.push(NotQualified::AccuracyLowerBelowFloor)
        }
        Some(_) => {}
    }
    if &aggregate.coverage < policy.min_coverage.decimal() {
        why.push(NotQualified::CoverageBelowFloor);
    }
    why
}

fn considered(
    aggregate: &Aggregate,
    model_id: Option<&str>,
    why_not: Vec<NotQualified>,
) -> ConsideredAggregate {
    ConsideredAggregate {
        model_id: model_id.map(str::to_string),
        question_id: aggregate.question_id.clone(),
        split: aggregate.split,
        scoring: aggregate.scoring,
        wilson_95: aggregate.wilson_95.clone(),
        coverage: aggregate.coverage.clone(),
        brier: aggregate.brier.clone(),
        log_loss: aggregate.log_loss.clone(),
        ece: aggregate.ece.clone(),
        qualified: why_not.is_empty(),
        why_not,
    }
}

fn shown(d: &Option<Decimal>) -> &str {
    d.as_ref().map_or("null", Decimal::as_str)
}

pub fn assess(
    models: &[&Model],
    family: &str,
    evidence: &DecisionEvidence,
    policy: &DecisionEvidencePolicy,
) -> Assessment {
    let question = policy.question_for_family.get(family);
    let mut entries: Vec<ConsideredAggregate> = Vec::new();
    for aggregate in evidence
        .aggregates
        .iter()
        .filter(|a| Some(&a.question_id) == question)
    {
        let reasons = counting_reasons(aggregate, policy);
        let joined: Vec<&&Model> = models.iter().filter(|m| joins(aggregate, m)).collect();
        if joined.is_empty() {
            let unjoined = if aggregate.model_card.is_none() {
                NotQualified::NoModelCard
            } else {
                NotQualified::NoRegistryModel
            };
            let mut why = vec![unjoined];
            why.extend(reasons);
            entries.push(considered(aggregate, None, why));
        } else {
            for m in joined {
                entries.push(considered(aggregate, Some(&m.id), reasons.clone()));
            }
        }
    }
    let floors = format!(
        "floors min_accuracy_lower {} and min_coverage {}",
        policy.min_accuracy_lower.as_str(),
        policy.min_coverage.as_str()
    );
    let unqualified = models
        .iter()
        .filter_map(|m| {
            let counting: Vec<&ConsideredAggregate> = entries
                .iter()
                .filter(|e| e.model_id.as_deref() == Some(m.id.as_str()))
                .filter(|e| !e.why_not.iter().any(|w| w.excludes_from_counting()))
                .collect();
            let detail = match question {
                None => format!(
                    "{}: no_counting_aggregate (decision_evidence.question_for_family has no entry for family `{family}`)",
                    m.id
                ),
                Some(q) if counting.is_empty() => {
                    format!("{}: no_counting_aggregate for question `{q}`", m.id)
                }
                Some(q) => {
                    let failing: Vec<String> = counting
                        .iter()
                        .filter(|e| !e.qualified)
                        .map(|e| {
                            format!(
                                "wilson_95 lower {} and coverage {}",
                                shown(&e.wilson_95[0]),
                                e.coverage.as_str()
                            )
                        })
                        .collect();
                    if failing.is_empty() {
                        return None;
                    }
                    format!(
                        "{}: question `{q}`: {} against {floors}",
                        m.id,
                        failing.join(", ")
                    )
                }
            };
            Some(Unqualified {
                model_id: m.id.clone(),
                detail,
            })
        })
        .collect();
    Assessment {
        considered: entries,
        unqualified,
    }
}
