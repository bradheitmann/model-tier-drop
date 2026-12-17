//! Routing policy: floors, ranking bands, disqualification thresholds, compositions and holdout.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

use crate::decision_evidence::{DecisionEvidencePolicy, Fraction};
use crate::route::BasisPoints;

/// The default policy file, embedded at compile time.
pub const POLICY_DEFAULT_JSON: &str = include_str!("../../../registry/policy.default.json");

pub const POLICY_V1: &str = "tier-drop.policy/1";
pub const POLICY_V2: &str = "tier-drop.policy/2";
pub const POLICY_V3: &str = "tier-drop.policy/3";
pub const POLICY_V4: &str = "tier-drop.policy/4";
pub const POLICY_V5: &str = "tier-drop.policy/5";
pub const PROBE_CORE_NEAR_ZERO_BP_GUESS: u16 = 500;
pub const REJECT_STALE_DEFAULT: bool = false;
pub const S1_MIN_ACCURACY_LOWER_GUESS: &str = "0.8";
pub const S1_MIN_COVERAGE_GUESS: &str = "0.9";
pub const DECISION_EVIDENCE_REQUIRED_GUESS: bool = false;
pub const POLICY_V1_THRESHOLD_SOURCE: &str = "unrecorded (tier-drop.policy/1)";
pub const POLICY_V1_CONFIDENCE_GUESS: Confidence = Confidence::P95;

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema_version: String,
    /// Try a tailored model first when one is bound to the task family.
    pub tailored_first: bool,
    /// Metrics every task must set a floor for; their mean is the ranking quality.
    pub required_floors: Vec<String>,
    /// Absolute quality difference treated as indifferent when ranking.
    pub quality_band: f64,
    /// Relative cost difference treated as indifferent when ranking.
    pub cost_band: f64,
    /// When recorded evidence disqualifies a tier.
    pub disqualify: DisqualifyPolicy,
    /// Panel composition settings.
    pub panel: PanelPolicy,
    /// Cascade composition settings.
    pub cascade: CascadePolicy,
    /// Whether deployments without observed QoS pass the QoS gate.
    pub allow_unmeasured_qos: bool,
    /// Offer open-weight singles before closed-weight ones within a tier (default true).
    #[serde(default = "default_true")]
    pub prefer_open_weight: bool,
    /// Offer singles on local deployments before remote ones within a tier (default true).
    #[serde(default = "default_true")]
    pub prefer_local: bool,
    /// Held-out split settings.
    pub holdout: HoldoutPolicy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_evidence: Option<DecisionEvidencePolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freshness: Option<FreshnessPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<RoutePolicy>,
}

impl Policy {
    pub fn decision_evidence(&self) -> DecisionEvidencePolicy {
        self.decision_evidence
            .clone()
            .unwrap_or_else(decision_evidence_guess)
    }

    pub fn freshness(&self) -> FreshnessPolicy {
        self.freshness.clone().unwrap_or(FreshnessPolicy {
            reject_stale: REJECT_STALE_DEFAULT,
        })
    }

    pub fn route(&self) -> RoutePolicy {
        self.route.clone().unwrap_or_else(route_guess)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FreshnessPolicy {
    pub reject_stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoutePolicy {
    #[serde(deserialize_with = "probe_core_near_zero_bp")]
    pub probe_core_near_zero_bp: BasisPoints,
}

fn probe_core_near_zero_bp<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BasisPoints, D::Error> {
    let value = u64::deserialize(deserializer)?;
    BasisPoints::at("route.probe_core_near_zero_bp", value).map_err(serde::de::Error::custom)
}

pub fn route_guess() -> RoutePolicy {
    RoutePolicy {
        probe_core_near_zero_bp: BasisPoints::try_from(u64::from(PROBE_CORE_NEAR_ZERO_BP_GUESS))
            .expect("the guessed threshold is at most 10000 basis points"),
    }
}

pub fn decision_evidence_guess() -> DecisionEvidencePolicy {
    let fraction = |text: &str| {
        Fraction::try_from(text.to_string()).expect("the guessed floors are fractions")
    };
    DecisionEvidencePolicy {
        required: DECISION_EVIDENCE_REQUIRED_GUESS,
        min_accuracy_lower: fraction(S1_MIN_ACCURACY_LOWER_GUESS),
        min_coverage: fraction(S1_MIN_COVERAGE_GUESS),
        question_for_family: BTreeMap::new(),
    }
}

/// Evidence threshold for a `floors_not_met` disqualification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DisqualifyPolicy {
    /// Minimum number of attempts before a tier can be disqualified.
    pub min_attempts: u64,
    pub max_pass_rate: f64,
    /// Require an attempt for every candidate the tier offers before `floors_not_met` (default true).
    #[serde(default = "default_true")]
    pub require_full_coverage: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_basis: Option<ThresholdBasis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<Confidence>,
}

impl DisqualifyPolicy {
    pub fn threshold_basis(&self) -> ThresholdBasis {
        self.threshold_basis
            .clone()
            .unwrap_or_else(|| ThresholdBasis::Guess {
                source: ThresholdSource(POLICY_V1_THRESHOLD_SOURCE.to_string()),
            })
    }

    pub fn confidence(&self) -> Confidence {
        self.confidence.unwrap_or(POLICY_V1_CONFIDENCE_GUESS)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ThresholdBasis {
    Guess { source: ThresholdSource },
    Measurement { source: ThresholdSource },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
pub struct ThresholdSource(String);

impl ThresholdSource {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ThresholdSource {
    type Error = String;

    fn try_from(source: String) -> Result<Self, Self::Error> {
        if source.trim().is_empty() {
            Err("threshold_basis.source is empty; name the amendment, eval run or measurement the threshold comes from".to_string())
        } else {
            Ok(ThresholdSource(source))
        }
    }
}

impl From<ThresholdSource> for String {
    fn from(source: ThresholdSource) -> String {
        source.0
    }
}

const Z_TWO_SIDED_0_90: f64 = 1.644_853_626_951_472_2;
const Z_TWO_SIDED_0_95: f64 = 1.959_963_984_540_054;
const Z_TWO_SIDED_0_99: f64 = 2.575_829_303_548_900_4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "f64", into = "f64")]
pub enum Confidence {
    P90,
    P95,
    P99,
}

impl Confidence {
    pub fn z(self) -> f64 {
        match self {
            Confidence::P90 => Z_TWO_SIDED_0_90,
            Confidence::P95 => Z_TWO_SIDED_0_95,
            Confidence::P99 => Z_TWO_SIDED_0_99,
        }
    }
}

impl TryFrom<f64> for Confidence {
    type Error = String;

    fn try_from(level: f64) -> Result<Self, Self::Error> {
        [Confidence::P90, Confidence::P95, Confidence::P99]
            .into_iter()
            .find(|c| f64::from(*c) == level)
            .ok_or_else(|| {
                format!(
                    "confidence {level} is not supported; this build supports 0.9, 0.95 and 0.99"
                )
            })
    }
}

impl From<Confidence> for f64 {
    fn from(confidence: Confidence) -> f64 {
        match confidence {
            Confidence::P90 => 0.9,
            Confidence::P95 => 0.95,
            Confidence::P99 => 0.99,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Panel composition settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelPolicy {
    /// Maximum number of panel members.
    pub max_members: u64,
}

/// Cascade composition settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CascadePolicy {
    /// Fraction of passed-through answers the auditor checks.
    pub audit_sample_rate: f64,
}

/// Held-out split settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HoldoutPolicy {
    /// Target fraction of source families held out.
    pub fraction: f64,
    /// Seed hashed with each source family.
    pub seed: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyFile {
    schema_version: String,
    tailored_first: bool,
    required_floors: Vec<String>,
    quality_band: f64,
    cost_band: f64,
    disqualify: DisqualifyPolicy,
    panel: PanelPolicy,
    cascade: CascadePolicy,
    allow_unmeasured_qos: bool,
    #[serde(default = "default_true")]
    prefer_open_weight: bool,
    #[serde(default = "default_true")]
    prefer_local: bool,
    holdout: HoldoutPolicy,
    #[serde(default)]
    decision_evidence: Option<DecisionEvidencePolicy>,
    #[serde(default)]
    freshness: Option<FreshnessPolicy>,
    #[serde(default)]
    route: Option<RoutePolicy>,
}

impl TryFrom<PolicyFile> for Policy {
    type Error = String;

    fn try_from(f: PolicyFile) -> Result<Self, Self::Error> {
        let d = &f.disqualify;
        let v2_missing = || -> Vec<&'static str> {
            [
                d.threshold_basis.is_none().then_some(
                    "disqualify.threshold_basis ({ \"kind\": \"guess\" | \"measurement\", \"source\": … })",
                ),
                d.confidence.is_none().then_some("disqualify.confidence (0.9, 0.95 or 0.99)"),
            ]
            .into_iter()
            .flatten()
            .collect()
        };
        let carries_decision_evidence = |version: &str| {
            f.decision_evidence.as_ref().map(|_| {
                format!("a {version} policy cannot carry decision_evidence; set schema_version to {POLICY_V3}")
            })
        };
        let carries_freshness = |version: &str| {
            f.freshness.as_ref().map(|_| {
                format!(
                    "a {version} policy cannot carry freshness; set schema_version to {POLICY_V4}"
                )
            })
        };
        let carries_route = |version: &str| {
            f.route.as_ref().map(|_| {
                format!("a {version} policy cannot carry route; set schema_version to {POLICY_V5}")
            })
        };
        let decision_evidence_shape = "decision_evidence ({ \"required\", \"min_accuracy_lower\", \"min_coverage\", \"question_for_family\" })";
        let mut problems: Vec<String> = Vec::new();
        match f.schema_version.as_str() {
            POLICY_V1 => {
                let carried: Vec<&str> = [
                    d.threshold_basis.is_some().then_some("disqualify.threshold_basis"),
                    d.confidence.is_some().then_some("disqualify.confidence"),
                ]
                .into_iter()
                .flatten()
                .collect();
                if !carried.is_empty() {
                    problems.push(format!(
                        "a {POLICY_V1} policy cannot carry {}; set schema_version to {POLICY_V2}",
                        carried.join(" or ")
                    ));
                }
                problems.extend(carries_decision_evidence(POLICY_V1));
                problems.extend(carries_freshness(POLICY_V1));
                problems.extend(carries_route(POLICY_V1));
            }
            POLICY_V2 => {
                let missing = v2_missing();
                if !missing.is_empty() {
                    problems.push(format!(
                        "a {POLICY_V2} policy requires {}",
                        missing.join(" and ")
                    ));
                }
                problems.extend(carries_decision_evidence(POLICY_V2));
                problems.extend(carries_freshness(POLICY_V2));
                problems.extend(carries_route(POLICY_V2));
            }
            POLICY_V3 => {
                let mut missing = v2_missing();
                if f.decision_evidence.is_none() {
                    missing.push(decision_evidence_shape);
                }
                if !missing.is_empty() {
                    problems.push(format!(
                        "a {POLICY_V3} policy requires {}",
                        missing.join(" and ")
                    ));
                }
                problems.extend(carries_freshness(POLICY_V3));
                problems.extend(carries_route(POLICY_V3));
            }
            version @ (POLICY_V4 | POLICY_V5) => {
                let mut missing = v2_missing();
                if f.decision_evidence.is_none() {
                    missing.push(decision_evidence_shape);
                }
                if f.freshness.is_none() {
                    missing.push("freshness ({ \"reject_stale\": true | false })");
                }
                if version == POLICY_V5 && f.route.is_none() {
                    missing.push("route ({ \"probe_core_near_zero_bp\": 0 to 10000 })");
                }
                if !missing.is_empty() {
                    problems.push(format!(
                        "a {version} policy requires {}",
                        missing.join(" and ")
                    ));
                }
                if version == POLICY_V4 {
                    problems.extend(carries_route(POLICY_V4));
                }
            }
            other => problems.push(format!(
                "policy schema_version `{other}` is not accepted; this build reads {POLICY_V1}, {POLICY_V2}, {POLICY_V3}, {POLICY_V4} and {POLICY_V5}; a newer version needs a newer tier-drop"
            )),
        }
        if let Some(de) = &f.decision_evidence {
            for (family, question) in &de.question_for_family {
                if family.trim().is_empty() || question.trim().is_empty() {
                    problems.push(format!(
                        "decision_evidence.question_for_family maps `{family}` to `{question}`; both the family and the question_id must be non-empty"
                    ));
                }
            }
        }
        if !problems.is_empty() {
            return Err(problems.join("; "));
        }
        Ok(Policy {
            schema_version: f.schema_version,
            tailored_first: f.tailored_first,
            required_floors: f.required_floors,
            quality_band: f.quality_band,
            cost_band: f.cost_band,
            disqualify: f.disqualify,
            panel: f.panel,
            cascade: f.cascade,
            allow_unmeasured_qos: f.allow_unmeasured_qos,
            prefer_open_weight: f.prefer_open_weight,
            prefer_local: f.prefer_local,
            holdout: f.holdout,
            decision_evidence: f.decision_evidence,
            freshness: f.freshness,
            route: f.route,
        })
    }
}

impl<'de> Deserialize<'de> for Policy {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let file = PolicyFile::deserialize(deserializer)?;
        Policy::try_from(file).map_err(serde::de::Error::custom)
    }
}

impl Default for Policy {
    /// The embedded `registry/policy.default.json`.
    fn default() -> Self {
        // The file is part of the crate and covered by a unit test, so parsing cannot fail at runtime.
        serde_json::from_str(POLICY_DEFAULT_JSON).expect("embedded policy.default.json is valid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn policy_default_equals_the_file_and_contract_values() {
        let p = Policy::default();
        let file: serde_json::Value = serde_json::from_str(POLICY_DEFAULT_JSON).unwrap();
        assert_eq!(serde_json::to_value(&p).unwrap(), file);
        assert_eq!(p.schema_version, "tier-drop.policy/5");
        assert_eq!(p.route, Some(route_guess()));
        assert_eq!(
            p.route().probe_core_near_zero_bp.get(),
            PROBE_CORE_NEAR_ZERO_BP_GUESS
        );
        assert_eq!(PROBE_CORE_NEAR_ZERO_BP_GUESS, 500);
        assert_eq!(
            p.freshness,
            Some(FreshnessPolicy {
                reject_stale: false
            })
        );
        assert!(!p.freshness().reject_stale);
        let de = p.decision_evidence();
        assert_eq!(Some(&de), p.decision_evidence.as_ref());
        assert_eq!(de, decision_evidence_guess());
        assert_eq!(de.min_accuracy_lower.as_str(), S1_MIN_ACCURACY_LOWER_GUESS);
        assert_eq!(de.min_coverage.as_str(), S1_MIN_COVERAGE_GUESS);
        assert_eq!(de.required, DECISION_EVIDENCE_REQUIRED_GUESS);
        assert!(!de.required);
        assert!(de.question_for_family.is_empty());
        assert!(p.tailored_first);
        assert_eq!(
            p.required_floors,
            vec!["quality", "accuracy", "completeness"]
        );
        assert_eq!(p.quality_band, 0.02);
        assert_eq!(p.cost_band, 0.10);
        assert_eq!(p.disqualify.min_attempts, 5);
        assert_eq!(p.disqualify.max_pass_rate, 0.5);
        assert!(p.disqualify.require_full_coverage);
        assert_eq!(p.disqualify.confidence(), Confidence::P95);
        match p.disqualify.threshold_basis() {
            ThresholdBasis::Guess { source } => {
                assert!(source
                    .as_str()
                    .contains("plan/amendments/2026-12-15-trustworthy-disqualification.md"));
                assert!(source.as_str().contains("2026-11-11"));
            }
            ThresholdBasis::Measurement { source } => {
                panic!("the default threshold has no measured source, got {source:?}")
            }
        }
        assert_eq!(p.panel.max_members, 3);
        assert_eq!(p.cascade.audit_sample_rate, 0.1);
        assert!(!p.allow_unmeasured_qos);
        assert!(p.prefer_open_weight);
        assert!(p.prefer_local);
        assert_eq!(p.holdout.fraction, 0.2);
        assert_eq!(p.holdout.seed, 20261019);
    }

    #[test]
    fn policy_rejects_unknown_fields() {
        let mut v: serde_json::Value = serde_json::from_str(POLICY_DEFAULT_JSON).unwrap();
        v["surprise"] = json!(1);
        assert!(serde_json::from_value::<Policy>(v).is_err());
        let mut v: serde_json::Value = serde_json::from_str(POLICY_DEFAULT_JSON).unwrap();
        v["disqualify"]["surprise"] = json!(1);
        assert!(serde_json::from_value::<Policy>(v).is_err());
    }

    fn with_disqualify(version: &str, disqualify: serde_json::Value) -> serde_json::Value {
        let mut v: serde_json::Value = serde_json::from_str(POLICY_DEFAULT_JSON).unwrap();
        v["schema_version"] = json!(version);
        v["disqualify"] = disqualify;
        if version != POLICY_V5 {
            v.as_object_mut().unwrap().remove("route");
        }
        if version != POLICY_V3 && version != POLICY_V4 && version != POLICY_V5 {
            v.as_object_mut().unwrap().remove("decision_evidence");
        }
        if version != POLICY_V4 && version != POLICY_V5 {
            v.as_object_mut().unwrap().remove("freshness");
        }
        v
    }

    fn refusal(v: serde_json::Value) -> String {
        serde_json::from_value::<Policy>(v)
            .expect_err("the policy must be refused")
            .to_string()
    }

    #[test]
    fn threshold_basis_is_required_in_a_v2_policy() {
        let v = with_disqualify(
            "tier-drop.policy/2",
            json!({ "min_attempts": 5, "max_pass_rate": 0.5, "require_full_coverage": true, "confidence": 0.95 }),
        );
        let e = refusal(v);
        assert!(e.contains("threshold_basis"), "{e}");
        assert!(e.contains("tier-drop.policy/2"), "{e}");
    }

    #[test]
    fn threshold_basis_is_a_closed_kind_with_a_non_empty_source() {
        for basis in [
            json!({ "kind": "guess", "source": "" }),
            json!({ "kind": "measurement", "source": "  " }),
            json!({ "kind": "hunch", "source": "x" }),
            json!({ "kind": "guess" }),
            json!({ "kind": "measurement", "source": "x", "extra": 1 }),
            json!("guess"),
        ] {
            let v = with_disqualify(
                "tier-drop.policy/2",
                json!({ "min_attempts": 5, "max_pass_rate": 0.5, "require_full_coverage": true, "confidence": 0.95, "threshold_basis": basis }),
            );
            refusal(v);
        }
        let v = with_disqualify(
            "tier-drop.policy/2",
            json!({ "min_attempts": 5, "max_pass_rate": 0.5, "require_full_coverage": true, "confidence": 0.95,
                    "threshold_basis": { "kind": "measurement", "source": "eval run er-0123456789abcdef" } }),
        );
        let p: Policy = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(
            p.disqualify.threshold_basis(),
            ThresholdBasis::Measurement {
                source: ThresholdSource::try_from("eval run er-0123456789abcdef".to_string())
                    .unwrap()
            }
        );
        assert_eq!(serde_json::to_value(&p).unwrap(), v);
    }

    #[test]
    fn threshold_basis_v2_confidence_is_required_and_closed() {
        let basis = json!({ "kind": "guess", "source": "a test" });
        let missing = with_disqualify(
            "tier-drop.policy/2",
            json!({ "min_attempts": 5, "max_pass_rate": 0.5, "threshold_basis": basis }),
        );
        let e = refusal(missing);
        assert!(e.contains("confidence"), "{e}");
        let unsupported = with_disqualify(
            "tier-drop.policy/2",
            json!({ "min_attempts": 5, "max_pass_rate": 0.5, "threshold_basis": basis, "confidence": 0.8 }),
        );
        let e = refusal(unsupported);
        assert!(e.contains("0.8") && e.contains("0.95"), "{e}");
        for (level, confidence) in [
            (0.9, Confidence::P90),
            (0.95, Confidence::P95),
            (0.99, Confidence::P99),
        ] {
            let v = with_disqualify(
                "tier-drop.policy/2",
                json!({ "min_attempts": 5, "max_pass_rate": 0.5, "threshold_basis": basis, "confidence": level }),
            );
            let p: Policy = serde_json::from_value(v).unwrap();
            assert_eq!(p.disqualify.confidence(), confidence);
            assert_eq!(f64::from(confidence), level);
        }
    }

    const POLICY_V1_WRITTEN_BEFORE_S22: &str = r#"{
  "schema_version": "tier-drop.policy/1",
  "tailored_first": true,
  "required_floors": ["quality", "accuracy", "completeness"],
  "quality_band": 0.02,
  "cost_band": 0.10,
  "disqualify": { "min_attempts": 5, "max_pass_rate": 0.5, "require_full_coverage": false },
  "panel": { "max_members": 3 },
  "cascade": { "audit_sample_rate": 0.1 },
  "allow_unmeasured_qos": false,
  "prefer_open_weight": true,
  "prefer_local": true,
  "holdout": { "fraction": 0.2, "seed": 20261019 }
}"#;

    #[test]
    fn threshold_basis_v1_policy_reads_as_an_unrecorded_guess_at_0_95() {
        let p: Policy =
            serde_json::from_str(POLICY_V1_WRITTEN_BEFORE_S22).expect("a /1 policy parses");
        assert_eq!(p.schema_version, "tier-drop.policy/1");
        assert_eq!(
            p.disqualify.threshold_basis(),
            ThresholdBasis::Guess {
                source: ThresholdSource::try_from("unrecorded (tier-drop.policy/1)".to_string())
                    .unwrap()
            }
        );
        assert_eq!(p.disqualify.confidence(), Confidence::P95);
        assert_eq!(p.disqualify.min_attempts, 5);
        assert!(!p.disqualify.require_full_coverage);
        let file: serde_json::Value = serde_json::from_str(POLICY_V1_WRITTEN_BEFORE_S22).unwrap();
        assert_eq!(serde_json::to_value(&p).unwrap(), file);
        assert_eq!(
            crate::canonical::seal(&p),
            "7f90ec4ef2b551d91b871a3ea41bb3e586158de67c11b9454c3c9912a0dd5976"
        );
    }

    #[test]
    fn threshold_basis_v1_policy_with_v2_fields_or_an_unknown_version_is_refused() {
        let mut v: serde_json::Value = serde_json::from_str(POLICY_V1_WRITTEN_BEFORE_S22).unwrap();
        v["disqualify"]["threshold_basis"] = json!({ "kind": "guess", "source": "x" });
        let e = refusal(v);
        assert!(e.contains("tier-drop.policy/1"), "{e}");
        let mut v: serde_json::Value = serde_json::from_str(POLICY_V1_WRITTEN_BEFORE_S22).unwrap();
        v["disqualify"]["confidence"] = json!(0.95);
        refusal(v);
        let mut v: serde_json::Value = serde_json::from_str(POLICY_DEFAULT_JSON).unwrap();
        v["schema_version"] = json!("tier-drop.policy/6");
        let e = refusal(v);
        assert!(e.contains("tier-drop.policy/6"), "{e}");
        assert!(e.contains("tier-drop.policy/5"), "{e}");
    }
}
