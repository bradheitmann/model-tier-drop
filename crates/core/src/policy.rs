//! Routing policy: floors, ranking bands, disqualification thresholds, compositions and holdout.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The default policy file, embedded at compile time.
pub const POLICY_DEFAULT_JSON: &str = include_str!("../../../registry/policy.default.json");

/// Routing policy (`tier-drop.policy/1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// Always `tier-drop.policy/1`.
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
}

/// Evidence threshold for a `floors_not_met` disqualification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DisqualifyPolicy {
    /// Minimum number of attempts before a tier can be disqualified.
    pub min_attempts: u64,
    /// Disqualify when the pass rate is at or below this value.
    pub max_pass_rate: f64,
    /// Require an attempt for every candidate the tier offers before `floors_not_met` (default true).
    #[serde(default = "default_true")]
    pub require_full_coverage: bool,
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
        assert_eq!(p.schema_version, "tier-drop.policy/2");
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
        let p: Policy = serde_json::from_str(POLICY_V1_WRITTEN_BEFORE_S22).expect("a /1 policy parses");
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
        v["schema_version"] = json!("tier-drop.policy/3");
        let e = refusal(v);
        assert!(e.contains("tier-drop.policy/3"), "{e}");
    }
}
