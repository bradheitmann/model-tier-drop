//! The provisioned-model registry: deployments, models by tier, embedding helpers, and `validate_registry`.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::execution_tier::{ExecutionTier, ModelKind};
use crate::money::micro_usd_from_usd;
use crate::task::{Task, TaskShape};
use crate::tier::Tier;

/// The example registry file, embedded at compile time.
pub const REGISTRY_EXAMPLE_JSON: &str = include_str!("../../../registry/registry.example.json");

/// A validation finding: a short snake_case code and a readable message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Issue {
    /// Short snake_case code, e.g. `unknown_deployment`.
    pub code: String,
    /// What is wrong and where.
    pub message: String,
}

/// Where a deployment runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Locality {
    /// On the operator's own equipment.
    Local,
    /// On a remote provider; task data leaves the operator's equipment.
    Remote,
}

/// QoS observed for a deployment over a window (measured values, supplied by the operator or harness).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QosObserved {
    /// Fraction of requests served (0..=1).
    pub availability: f64,
    /// 95th percentile latency in milliseconds.
    pub p95_latency_ms: u64,
    /// Fraction of requests that errored (0..=1).
    pub error_rate: f64,
    /// First date of the observation window.
    pub window_started: String,
    /// Last date of the observation window.
    pub window_ended: String,
    /// Number of requests observed.
    pub sample_count: u64,
}

/// A place models are served from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Deployment {
    /// Deployment id referenced by models (an id, never a hostname).
    pub id: String,
    /// Provider label.
    pub provider: String,
    /// Local or remote.
    pub locality: Locality,
    /// Observed QoS, or null when unmeasured.
    pub qos: Option<QosObserved>,
}

/// Price of a model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cost {
    pub input_micro_usd_per_mtok: u64,
    pub output_micro_usd_per_mtok: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CostWire {
    #[serde(default)]
    input_micro_usd_per_mtok: Option<u64>,
    #[serde(default)]
    output_micro_usd_per_mtok: Option<u64>,
    #[serde(default)]
    input_usd_per_mtok: Option<f64>,
    #[serde(default)]
    output_usd_per_mtok: Option<f64>,
}

impl<'de> Deserialize<'de> for Cost {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Cost, D::Error> {
        let wire = CostWire::deserialize(deserializer)?;
        let invalid = |what: &str| {
            serde::de::Error::custom(format!(
                "cost {what}; state both `input_micro_usd_per_mtok` and `output_micro_usd_per_mtok` as integers, or leave the model's cost null when unpriced"
            ))
        };
        match (
            wire.input_micro_usd_per_mtok,
            wire.output_micro_usd_per_mtok,
            wire.input_usd_per_mtok,
            wire.output_usd_per_mtok,
        ) {
            (Some(input), Some(output), None, None) => Ok(Cost {
                input_micro_usd_per_mtok: input,
                output_micro_usd_per_mtok: output,
            }),
            (None, None, Some(input), Some(output)) => Ok(Cost {
                input_micro_usd_per_mtok: micro_usd_from_usd(input)
                    .map_err(serde::de::Error::custom)?,
                output_micro_usd_per_mtok: micro_usd_from_usd(output)
                    .map_err(serde::de::Error::custom)?,
            }),
            (_, _, None, None) => Err(invalid("states only one of its two prices")),
            _ => Err(invalid(
                "mixes micro-USD and USD fields or states one price",
            )),
        }
    }
}

impl Cost {
    /// Ordering key for "cheapest": input plus output price per million tokens.
    // decision: the contract orders by "cost" without naming a token mix; the sum of the
    // two prices is used, which ranks models the same way for any mix where both prices
    // move together and needs no per-task token estimate.
    pub fn key(&self) -> u64 {
        self.input_micro_usd_per_mtok
            .saturating_add(self.output_micro_usd_per_mtok)
    }
}

/// Speed of a model (null when unknown).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Speed {
    /// Output tokens per second.
    pub output_tokens_per_second: Option<f64>,
    /// Median latency in milliseconds.
    pub median_latency_ms: Option<u64>,
}

/// A provisioned model that can be a routing candidate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Model {
    /// Model id.
    pub id: String,
    /// Human-readable name.
    pub display_name: String,
    /// The tier the model belongs to.
    pub tier: Tier,
    /// The deployment serving it.
    pub deployment_id: String,
    /// Whether the weights are open.
    pub open_weight: bool,
    /// Reasoning levels in preference order; `["none"]` when the model has no levels.
    pub reasoning_levels: Vec<String>,
    /// Task shapes served; empty means any shape.
    pub shapes: Vec<TaskShape>,
    /// Task families bound; empty means any family (not allowed for tiers 2 and 5).
    pub families: Vec<String>,
    pub cost: Option<Cost>,
    /// Speed.
    pub speed: Speed,
    /// Context window in tokens.
    pub context_window: u64,
    /// Maker and architecture family (`qwen`, `deepseek`, `glm`); optional, and a missing value
    /// counts as a different lineage in `adjacent`. A model-atlas card fact (amendment 2026-10-31).
    #[serde(default)]
    pub lineage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atlas_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atlas_route: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_tier: Option<ExecutionTier>,
    #[serde(default, skip_serializing_if = "ModelKind::is_model")]
    pub kind: ModelKind,
    #[serde(skip)]
    #[schemars(skip)]
    kind_declared: bool,
    /// Free text.
    pub notes: String,
}

impl Model {
    pub fn atlas_route_id(&self) -> Option<&str> {
        self.atlas_route
            .as_deref()
            .and_then(|r| r.strip_prefix("model-atlas:"))
            .and_then(|rest| rest.split_once('@'))
            .map(|(route, _)| route)
    }

    pub fn atlas_route_export_version(&self) -> Option<&str> {
        self.atlas_route
            .as_deref()
            .and_then(|r| r.strip_prefix("model-atlas:"))
            .and_then(|rest| rest.split_once('@'))
            .map(|(_, version)| version)
    }

    pub fn atlas_ref_card(&self) -> Option<&str> {
        self.atlas_ref
            .as_deref()
            .and_then(|r| r.strip_prefix("model-atlas:"))
            .and_then(|rest| rest.split_once('@'))
            .map(|(card, _)| card)
    }

    pub fn effective_execution_tier(&self) -> ExecutionTier {
        self.execution_tier
            .unwrap_or_else(|| ExecutionTier::default_for(self.tier))
    }

    pub fn is_frontier_elite(&self) -> bool {
        self.effective_execution_tier() == ExecutionTier::FrontierElite
    }

    pub fn is_deterministic_tool(&self) -> bool {
        self.kind == ModelKind::DeterministicTool
    }

    pub fn cost_key(&self) -> Option<u64> {
        self.cost.as_ref().map(Cost::key)
    }

    /// Whether the model can serve the task's shape and family.
    pub fn fits(&self, task: &Task) -> bool {
        self.fits_family(&task.family)
            && (self.shapes.is_empty() || self.shapes.contains(&task.shape))
    }

    /// Whether the model's `families` is empty or contains `family`.
    pub fn fits_family(&self, family: &str) -> bool {
        self.families.is_empty() || self.families.iter().any(|f| f == family)
    }

    /// Whether `families` explicitly contains `family`.
    pub fn binds_family(&self, family: &str) -> bool {
        self.families.iter().any(|f| f == family)
    }

    /// The first (lowest) reasoning level, or `none` when the list is empty.
    pub fn lowest_level(&self) -> &str {
        self.reasoning_levels
            .first()
            .map(String::as_str)
            .unwrap_or("none")
    }
}

/// An embedding model: a helper tool usable by any tier, never a routing candidate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EmbeddingModel {
    /// Embedding model id (must not equal any model id).
    pub id: String,
    /// The deployment serving it.
    pub deployment_id: String,
    /// Vector dimensions.
    pub dimensions: u64,
    /// Free text.
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    pub schema_version: String,
    /// YYYY-MM-DD date the model names and values were current; binds disqualifications.
    pub as_of: String,
    /// Free text about the registry as a whole.
    // decision: the contract types registry-level `notes` as `string | null`; it is optional
    // (null or absent both parse to None) and the example uses it to say once that its numbers
    // are example values, not measurements.
    #[serde(default)]
    pub notes: Option<String>,
    /// Deployments.
    pub deployments: Vec<Deployment>,
    /// Routing-candidate models.
    pub models: Vec<Model>,
    /// Embedding helpers.
    pub embeddings: Vec<EmbeddingModel>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegistryWire {
    schema_version: String,
    as_of: String,
    #[serde(default)]
    notes: Option<String>,
    deployments: Vec<Deployment>,
    models: Vec<serde_json::Value>,
    embeddings: Vec<EmbeddingModel>,
}

impl<'de> Deserialize<'de> for Registry {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Registry, D::Error> {
        let wire = RegistryWire::deserialize(deserializer)?;
        let models = wire
            .models
            .into_iter()
            .enumerate()
            .map(|(index, value)| {
                let kind_declared = value.get("kind").is_some();
                serde_json::from_value::<Model>(value)
                    .map(|model| Model {
                        kind_declared,
                        ..model
                    })
                    .map_err(|e| serde::de::Error::custom(format!("models[{index}]: {e}")))
            })
            .collect::<Result<Vec<Model>, D::Error>>()?;
        let mut registry = Registry {
            schema_version: wire.schema_version,
            as_of: wire.as_of,
            notes: wire.notes,
            deployments: wire.deployments,
            models,
            embeddings: wire.embeddings,
        };
        if registry.schema_version == REGISTRY_V1 {
            registry.read_zero_local_tariffs_as_unpriced();
        }
        Ok(registry)
    }
}

impl Registry {
    fn read_zero_local_tariffs_as_unpriced(&mut self) {
        let local: BTreeSet<String> = self
            .deployments
            .iter()
            .filter(|d| d.locality == Locality::Local)
            .map(|d| d.id.clone())
            .collect();
        for m in &mut self.models {
            let free = Cost {
                input_micro_usd_per_mtok: 0,
                output_micro_usd_per_mtok: 0,
            };
            if local.contains(&m.deployment_id) && m.cost.as_ref() == Some(&free) {
                m.cost = None;
            }
        }
    }

    /// The embedded `registry/registry.example.json`.
    pub fn example() -> Registry {
        // The file is part of the crate and covered by a unit test, so parsing cannot fail at runtime.
        serde_json::from_str(REGISTRY_EXAMPLE_JSON)
            .expect("embedded registry.example.json is valid")
    }

    /// Look up a model by id.
    pub fn model(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }

    /// Look up a deployment by id.
    pub fn deployment(&self, id: &str) -> Option<&Deployment> {
        self.deployments.iter().find(|d| d.id == id)
    }
}

const REGISTRY_V1: &str = "tier-drop.registry/1";
const REGISTRY_V2: &str = "tier-drop.registry/2";
const REGISTRY_V3: &str = "tier-drop.registry/3";
/// Registry versions this build accepts, oldest first.
const ACCEPTED_REGISTRY_VERSIONS: [&str; 3] = [REGISTRY_V1, REGISTRY_V2, REGISTRY_V3];
const EXECUTION_FIELD_VERSIONS: [&str; 1] = [REGISTRY_V3];

fn issue(code: &str, message: String) -> Issue {
    Issue {
        code: code.to_string(),
        message,
    }
}

fn is_card_slug(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

fn is_export_version(s: &str) -> bool {
    let Some((date, n)) = s.split_once('-') else {
        return false;
    };
    let parts: Vec<&str> = date.split('.').collect();
    parts.len() == 3
        && parts[0].len() == 4
        && parts[1].len() == 2
        && parts[2].len() == 2
        && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit()))
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
}

fn is_atlas_ref(s: &str) -> bool {
    s.strip_prefix("model-atlas:")
        .and_then(|rest| rest.split_once('@'))
        .is_some_and(|(card, version)| is_card_slug(card) && is_export_version(version))
}

fn is_atlas_route(s: &str) -> bool {
    s.strip_prefix("model-atlas:")
        .and_then(|rest| rest.split_once('@'))
        .is_some_and(|(route, version)| {
            route
                .strip_prefix("route.")
                .is_some_and(|rest| is_card_slug(rest) && rest.contains('.'))
                && is_export_version(version)
        })
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// Structural checks on a registry; an empty list means valid.
pub fn validate_registry(registry: &Registry) -> Vec<Issue> {
    let mut issues = Vec::new();
    if !ACCEPTED_REGISTRY_VERSIONS.contains(&registry.schema_version.as_str()) {
        issues.push(issue(
            "unsupported_schema_version",
            format!(
                "schema_version `{}` is not accepted; this build accepts {}",
                registry.schema_version,
                ACCEPTED_REGISTRY_VERSIONS.join(", ")
            ),
        ));
    } else if registry.schema_version == REGISTRY_V1
        && registry.models.iter().any(|m| m.lineage.is_some())
    {
        // decision: lineage arrived after /1 was published, so a /1 label cannot promise it
        // (amendment 2026-11-05); the sender relabels the registry rather than losing the move.
        issues.push(issue(
            "lineage_requires_registry_v2",
            format!("a {REGISTRY_V1} registry cannot carry `lineage`; label it {REGISTRY_V2}"),
        ));
    }
    if registry.schema_version == REGISTRY_V1
        && registry.models.iter().any(|m| m.atlas_ref.is_some())
    {
        issues.push(issue(
            "atlas_ref_requires_registry_v2",
            format!("a {REGISTRY_V1} registry cannot carry `atlas_ref`; label it {REGISTRY_V2}"),
        ));
    }
    let before_v3 =
        registry.schema_version == REGISTRY_V1 || registry.schema_version == REGISTRY_V2;
    if before_v3 && registry.models.iter().any(|m| m.execution_tier.is_some()) {
        issues.push(issue(
            "execution_tier_requires_registry_v3",
            format!(
                "a {} registry cannot carry `execution_tier`; it is accepted only in {}",
                registry.schema_version,
                EXECUTION_FIELD_VERSIONS.join(", ")
            ),
        ));
    }
    if before_v3 && registry.models.iter().any(|m| m.kind_declared) {
        issues.push(issue(
            "kind_requires_registry_v3",
            format!(
                "a {} registry cannot carry `kind`; it is accepted only in {}",
                registry.schema_version,
                EXECUTION_FIELD_VERSIONS.join(", ")
            ),
        ));
    }
    if before_v3 && registry.models.iter().any(|m| m.atlas_route.is_some()) {
        issues.push(issue(
            "atlas_route_requires_registry_v3",
            format!(
                "a {} registry cannot carry `atlas_route`; it is accepted only in {}",
                registry.schema_version,
                EXECUTION_FIELD_VERSIONS.join(", ")
            ),
        ));
    }
    if !is_date(&registry.as_of) {
        issues.push(issue(
            "invalid_as_of",
            format!("as_of `{}` is not YYYY-MM-DD", registry.as_of),
        ));
    }
    let mut deployment_ids = BTreeSet::new();
    for d in &registry.deployments {
        if !deployment_ids.insert(d.id.as_str()) {
            issues.push(issue(
                "duplicate_deployment_id",
                format!("deployment id `{}` appears more than once", d.id),
            ));
        }
    }
    let mut model_ids = BTreeSet::new();
    for m in &registry.models {
        if !model_ids.insert(m.id.as_str()) {
            issues.push(issue(
                "duplicate_model_id",
                format!("model id `{}` appears more than once", m.id),
            ));
        }
        if !deployment_ids.contains(m.deployment_id.as_str()) {
            issues.push(issue(
                "unknown_deployment",
                format!(
                    "model `{}` names unknown deployment `{}`",
                    m.id, m.deployment_id
                ),
            ));
        }
        if let Some(reference) = &m.atlas_ref {
            if !is_atlas_ref(reference) {
                issues.push(issue(
                    "atlas_ref_malformed",
                    format!(
                        "model `{}` has atlas_ref `{reference}`; expected model-atlas:<card>@<YYYY.MM.DD-N> with a lower-case card id",
                        m.id
                    ),
                ));
            }
        }
        if let Some(reference) = &m.atlas_route {
            if !is_atlas_route(reference) {
                issues.push(issue(
                    "atlas_route_malformed",
                    format!(
                        "model `{}` has atlas_route `{reference}`; expected model-atlas:<route id>@<YYYY.MM.DD-N> with the route id copied from the export",
                        m.id
                    ),
                ));
            }
        }
        // decision: an empty `shapes` means any shape, which includes non-decision shapes,
        // so a tier-1 model must list its decision shapes explicitly.
        if m.tier == Tier::SystemOne
            && !m.is_deterministic_tool()
            && (m.shapes.is_empty() || m.shapes.iter().any(|s| !s.is_decision()))
        {
            issues.push(issue(
                "tier1_non_decision_shape",
                format!(
                    "tier-1 model `{}` must list only decision shapes (classify, choose, route, yes_no)",
                    m.id
                ),
            ));
        }
        if let Some(value) = m.execution_tier {
            if !ExecutionTier::allowed_for(m.tier).contains(&value) {
                let allowed: Vec<&str> = ExecutionTier::allowed_for(m.tier)
                    .iter()
                    .map(|e| e.as_str())
                    .collect();
                issues.push(issue(
                    "execution_tier_incompatible",
                    format!(
                        "model `{}` is tier {} and cannot have execution_tier `{}`; allowed: {}",
                        m.id,
                        m.tier.as_str(),
                        value.as_str(),
                        allowed.join(", ")
                    ),
                ));
            }
        }
        if m.is_deterministic_tool() {
            if m.tier != Tier::SystemOne {
                issues.push(issue(
                    "deterministic_tool_outside_system_one",
                    format!(
                        "deterministic tool `{}` is tier {}; a tool is a system_one entry",
                        m.id,
                        m.tier.as_str()
                    ),
                ));
            }
            if m.shapes.is_empty() {
                issues.push(issue(
                    "deterministic_tool_without_shapes",
                    format!(
                        "deterministic tool `{}` lists no shapes; an empty list means any shape and a tool must name the shapes it serves",
                        m.id
                    ),
                ));
            }
            if !m.reasoning_levels.is_empty() && m.reasoning_levels != ["none"] {
                issues.push(issue(
                    "deterministic_tool_reasoning_levels",
                    format!(
                        "deterministic tool `{}` lists reasoning levels {:?}; a tool lists exactly [\"none\"]",
                        m.id, m.reasoning_levels
                    ),
                ));
            }
        }
        if matches!(m.tier, Tier::Specialised | Tier::Tailored) && m.families.is_empty() {
            issues.push(issue(
                "empty_families",
                format!(
                    "{} model `{}` must bind at least one task family",
                    m.tier.as_str(),
                    m.id
                ),
            ));
        }
        if m.reasoning_levels.is_empty() {
            issues.push(issue(
                "empty_reasoning_levels",
                format!(
                    "model `{}` lists no reasoning levels (use [\"none\"])",
                    m.id
                ),
            ));
        }
    }
    let mut embedding_ids = BTreeSet::new();
    for e in &registry.embeddings {
        if model_ids.contains(e.id.as_str()) {
            issues.push(issue(
                "embedding_id_collision",
                format!(
                    "embedding model `{}` reuses a model id; embeddings are helpers and cannot be routing candidates",
                    e.id
                ),
            ));
        }
        if !embedding_ids.insert(e.id.as_str()) {
            issues.push(issue(
                "duplicate_embedding_id",
                format!("embedding id `{}` appears more than once", e.id),
            ));
        }
        if !deployment_ids.contains(e.deployment_id.as_str()) {
            issues.push(issue(
                "unknown_deployment",
                format!(
                    "embedding model `{}` names unknown deployment `{}`",
                    e.id, e.deployment_id
                ),
            ));
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(r: &Registry) -> Vec<String> {
        validate_registry(r).into_iter().map(|i| i.code).collect()
    }

    fn without_lineage(version: &str) -> Registry {
        let mut r = Registry::example();
        r.schema_version = version.to_string();
        for m in &mut r.models {
            m.lineage = None;
            m.atlas_ref = None;
        }
        r
    }

    #[test]
    fn registry_v2_with_lineage_is_valid() {
        let mut r = Registry::example();
        r.schema_version = "tier-drop.registry/2".to_string();
        assert!(r.models.iter().any(|m| m.lineage.is_some()));
        assert_eq!(validate_registry(&r), vec![]);
    }

    #[test]
    fn registry_v1_without_lineage_is_valid() {
        assert_eq!(
            validate_registry(&without_lineage("tier-drop.registry/1")),
            vec![]
        );
        // a /2 registry may also omit lineage
        assert_eq!(
            validate_registry(&without_lineage("tier-drop.registry/2")),
            vec![]
        );
    }

    #[test]
    fn registry_v1_with_lineage_names_v2() {
        let mut r = without_lineage("tier-drop.registry/1");
        r.models[0].lineage = Some("qwen".to_string());
        let issues = validate_registry(&r);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].code, "lineage_requires_registry_v2");
        assert!(
            issues[0].message.contains("tier-drop.registry/2"),
            "{}",
            issues[0].message
        );
    }

    #[test]
    fn registry_unknown_version_lists_accepted() {
        let r = without_lineage("tier-drop.registry/4");
        let issues = validate_registry(&r);
        assert_eq!(codes(&r), vec!["unsupported_schema_version".to_string()]);
        let message = &issues[0].message;
        assert!(message.contains("tier-drop.registry/1"), "{message}");
        assert!(message.contains("tier-drop.registry/2"), "{message}");
        assert!(message.contains("tier-drop.registry/3"), "{message}");
    }

    #[test]
    fn registry_lineage_is_optional_and_the_example_sets_it() {
        // a registry file whose models carry no lineage at all still parses and validates
        let mut v: serde_json::Value = serde_json::from_str(REGISTRY_EXAMPLE_JSON).unwrap();
        for m in v["models"].as_array_mut().unwrap() {
            m.as_object_mut().unwrap().remove("lineage");
        }
        let r: Registry = serde_json::from_value(v).unwrap();
        assert!(r.models.iter().all(|m| m.lineage.is_none()));
        assert_eq!(validate_registry(&r), vec![]);
        // the example sets a lineage on every model, and it is a plain word (no hostnames or urls)
        let example = Registry::example();
        for m in &example.models {
            let lineage = m
                .lineage
                .as_deref()
                .unwrap_or_else(|| panic!("model `{}` has no lineage", m.id));
            assert!(!lineage.is_empty(), "model `{}` has an empty lineage", m.id);
            assert!(
                lineage
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "model `{}` lineage `{lineage}` is not a plain lower-case word",
                m.id
            );
        }
        assert_eq!(
            example
                .model("deepseek-4.1-flash")
                .unwrap()
                .lineage
                .as_deref(),
            Some("deepseek")
        );
        // The record schema keeps `lineage` optional: nullable, absent from `required`, and recorded
        // with a null default, which is what `#[serde(default)]` puts there. Dropping that attribute
        // drops the default and turns this assertion red.
        fn model_schema(v: &serde_json::Value) -> Option<&serde_json::Value> {
            match v {
                serde_json::Value::Object(m) => {
                    if m.get("properties").and_then(|p| p.get("lineage")).is_some() {
                        Some(v)
                    } else {
                        m.values().find_map(model_schema)
                    }
                }
                serde_json::Value::Array(a) => a.iter().find_map(model_schema),
                _ => None,
            }
        }
        let schemas = crate::schemas();
        let registry_schema = schemas["registry"].as_value();
        let model = model_schema(registry_schema).expect("the registry schema describes a model");
        let lineage = &model["properties"]["lineage"];
        assert_eq!(
            lineage["type"],
            serde_json::json!(["string", "null"]),
            "lineage must be nullable"
        );
        assert!(
            lineage.get("default").is_some_and(|d| d.is_null()),
            "lineage must record a null default: {lineage}"
        );
        assert!(
            model["required"]
                .as_array()
                .is_some_and(|r| !r.iter().any(|x| x == "lineage")),
            "lineage must not be required"
        );
    }

    #[test]
    fn registry_example_parses_and_is_valid() {
        let r = Registry::example();
        assert_eq!(validate_registry(&r), vec![]);
        assert_eq!(r.as_of, "2026-10-19");
        assert!(r
            .notes
            .as_deref()
            .unwrap_or_default()
            .contains("example values, not measurements"));
        for t in Tier::ALL {
            assert!(r.models.iter().any(|m| m.tier == t), "no {t:?} model");
        }
        assert_eq!(r.embeddings.len(), 2);
        let text = example_text_outside_atlas_ref(REGISTRY_EXAMPLE_JSON);
        for banned in ["http", "://", "www.", "api_key", "apikey", "secret", "@"] {
            assert!(!text.contains(banned), "example contains `{banned}`");
        }
    }

    fn example_text_outside_atlas_ref(source: &str) -> String {
        let mut v: serde_json::Value = serde_json::from_str(source).unwrap();
        for m in v["models"].as_array_mut().unwrap() {
            m.as_object_mut().unwrap().remove("atlas_ref");
        }
        v.to_string().to_lowercase()
    }

    #[test]
    fn registry_example_ban_holds_outside_atlas_ref_and_catches_notes() {
        let mut v: serde_json::Value = serde_json::from_str(REGISTRY_EXAMPLE_JSON).unwrap();
        v["models"][5]["notes"] = serde_json::json!("see http example");
        let text = example_text_outside_atlas_ref(&v.to_string());
        assert!(text.contains("http"));
        let mut v: serde_json::Value = serde_json::from_str(REGISTRY_EXAMPLE_JSON).unwrap();
        v["models"][5]["atlas_ref"] =
            serde_json::json!("model-atlas:deepseek-v4.1-flash@2026.11.17-7");
        let text = example_text_outside_atlas_ref(&v.to_string());
        for banned in ["http", "://", "www.", "api_key", "apikey", "secret", "@"] {
            assert!(
                !text.contains(banned),
                "text outside atlas_ref has `{banned}`"
            );
        }
    }

    #[test]
    fn registry_example_uses_llm_serve_deployment_ids() {
        let r = Registry::example();
        for old in ["local-mbp", "local-mini"] {
            assert!(
                r.deployment(old).is_none(),
                "deployment `{old}` is still present"
            );
            assert!(
                r.models.iter().all(|m| m.deployment_id != old)
                    && r.embeddings.iter().all(|e| e.deployment_id != old),
                "something still names `{old}`"
            );
        }
        for id in ["omlx-mbp", "omlx-mini"] {
            assert!(r.deployment(id).is_some(), "deployment `{id}` is missing");
        }
        let on = |id: &str| -> Vec<&str> {
            r.models
                .iter()
                .filter(|m| m.deployment_id == id)
                .map(|m| m.id.as_str())
                .collect()
        };
        assert_eq!(on("omlx-mini"), vec!["jev", "laya", "scaledown"]);
        assert_eq!(
            on("omlx-mbp"),
            vec![
                "docling",
                "qwen-ocr",
                "qwen-3.8-27b",
                "invoice-total-tailored"
            ]
        );
    }

    fn with_one_atlas_ref(version: &str, value: &str) -> Registry {
        let mut v: serde_json::Value = serde_json::from_str(REGISTRY_EXAMPLE_JSON).unwrap();
        v["schema_version"] = serde_json::json!(version);
        for m in v["models"].as_array_mut().unwrap() {
            let m = m.as_object_mut().unwrap();
            m.remove("lineage");
            m.remove("atlas_ref");
        }
        v["models"][5]["atlas_ref"] = serde_json::json!(value);
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn registry_atlas_ref_valid_form_on_v2_is_clean() {
        for value in [
            "model-atlas:deepseek-v4.1-flash@2026.11.17-7",
            "model-atlas:qwen3.8-27b@2026.11.17-7",
            "model-atlas:glm-5.3-flash@2026.12.01-12",
            "model-atlas:0@2026.01.01-0",
        ] {
            let r = with_one_atlas_ref("tier-drop.registry/2", value);
            assert_eq!(
                serde_json::to_value(&r).unwrap()["models"][5]["atlas_ref"],
                value
            );
            assert_eq!(validate_registry(&r), vec![], "{value}");
        }
    }

    #[test]
    fn registry_atlas_ref_malformed_names_the_model() {
        for value in [
            "",
            "deepseek-v4.1-flash@2026.11.17-7",
            "atlas:deepseek-v4.1-flash@2026.11.17-7",
            "model-atlas:deepseek-v4.1-flash",
            "model-atlas:DeepSeek-v4.1-flash@2026.11.17-7",
            "model-atlas:@2026.11.17-7",
            "model-atlas:-x@2026.11.17-7",
            "model-atlas:.x@2026.11.17-7",
            "model-atlas:x y@2026.11.17-7",
            "model-atlas:x_y@2026.11.17-7",
            "model-atlas:x@2026.11.17",
            "model-atlas:x@2026.11.17-",
            "model-atlas:x@2026-11-17-7",
            "model-atlas:x@26.11.17-7",
            "model-atlas:x@2026.1.17-7",
            "model-atlas:x@2026.11.17-7a",
            "model-atlas:x@2026.11.17-7@1",
            "model-atlas:x@@2026.11.17-7",
            " model-atlas:x@2026.11.17-7",
            "model-atlas:x@2026.11.17-7 ",
        ] {
            let r = with_one_atlas_ref("tier-drop.registry/2", value);
            let issues = validate_registry(&r);
            assert_eq!(issues.len(), 1, "`{value}`: {issues:?}");
            assert_eq!(issues[0].code, "atlas_ref_malformed", "`{value}`");
            assert!(
                issues[0].message.contains("deepseek-4.1-flash"),
                "`{value}`: {}",
                issues[0].message
            );
        }
    }

    #[test]
    fn registry_v1_with_atlas_ref_names_v2() {
        let r = with_one_atlas_ref(
            "tier-drop.registry/1",
            "model-atlas:deepseek-v4.1-flash@2026.11.17-7",
        );
        let issues = validate_registry(&r);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].code, "atlas_ref_requires_registry_v2");
        assert!(
            issues[0].message.contains("tier-drop.registry/2"),
            "{}",
            issues[0].message
        );
    }

    #[test]
    fn registry_atlas_ref_is_optional_and_skipped_when_absent() {
        let r = with_one_atlas_ref(
            "tier-drop.registry/2",
            "model-atlas:deepseek-v4.1-flash@2026.11.17-7",
        );
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(
            v["models"][5]["atlas_ref"],
            "model-atlas:deepseek-v4.1-flash@2026.11.17-7"
        );
        assert!(v["models"][4].get("atlas_ref").is_none());
        let mut v: serde_json::Value = serde_json::from_str(REGISTRY_EXAMPLE_JSON).unwrap();
        for m in v["models"].as_array_mut().unwrap() {
            m.as_object_mut().unwrap().remove("atlas_ref");
        }
        let r: Registry = serde_json::from_value(v).unwrap();
        assert!(serde_json::to_value(&r).unwrap()["models"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m.get("atlas_ref").is_none()));
        assert_eq!(validate_registry(&r), vec![]);
        let schemas = crate::schemas();
        let text = schemas["registry"].as_value().to_string();
        assert!(text.contains("atlas_ref"));
    }

    #[test]
    fn registry_rejects_tier1_model_with_non_decision_shape() {
        let mut r = Registry::example();
        let m = r
            .models
            .iter_mut()
            .find(|m| m.tier == Tier::SystemOne)
            .unwrap();
        m.shapes.push(TaskShape::Generate);
        assert_eq!(codes(&r), vec!["tier1_non_decision_shape"]);
    }

    #[test]
    fn registry_rejects_tier2_and_tier5_models_without_families() {
        let mut r = Registry::example();
        for m in r.models.iter_mut() {
            if matches!(m.tier, Tier::Specialised | Tier::Tailored) {
                m.families.clear();
            }
        }
        let n = r
            .models
            .iter()
            .filter(|m| matches!(m.tier, Tier::Specialised | Tier::Tailored))
            .count();
        let c = codes(&r);
        assert_eq!(c.len(), n);
        assert!(c.iter().all(|c| c == "empty_families"));
        assert!(n >= 4);
    }

    #[test]
    fn registry_rejects_unknown_deployment() {
        let mut r = Registry::example();
        r.models[0].deployment_id = "nowhere".into();
        assert_eq!(codes(&r), vec!["unknown_deployment"]);
    }

    #[test]
    fn registry_rejects_embedding_offered_as_candidate() {
        let mut r = Registry::example();
        r.embeddings[0].id = r.models[3].id.clone();
        assert_eq!(codes(&r), vec!["embedding_id_collision"]);
        // An embedding cannot be written as a model: the embedding shape is not a Model.
        let v = serde_json::to_value(&Registry::example().embeddings[0]).unwrap();
        assert!(serde_json::from_value::<Model>(v).is_err());
    }

    #[test]
    fn registry_rejects_duplicates_and_empty_levels() {
        let mut r = Registry::example();
        let dup = r.models[5].clone();
        r.models.push(dup);
        r.models[4].reasoning_levels.clear();
        assert_eq!(
            codes(&r),
            vec!["empty_reasoning_levels", "duplicate_model_id"]
        );
    }

    #[test]
    fn registry_rejects_unknown_fields() {
        let mut v: serde_json::Value = serde_json::from_str(REGISTRY_EXAMPLE_JSON).unwrap();
        v["models"][0]["hostname"] = serde_json::json!("x");
        assert!(serde_json::from_value::<Registry>(v).is_err());
    }

    #[test]
    fn registry_notes_may_be_null_or_absent() {
        let mut v: serde_json::Value = serde_json::from_str(REGISTRY_EXAMPLE_JSON).unwrap();
        v["notes"] = serde_json::Value::Null;
        let r: Registry = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(r.notes, None);
        assert_eq!(validate_registry(&r), vec![]);
        assert_eq!(
            serde_json::to_value(&r).unwrap()["notes"],
            serde_json::Value::Null
        );
        v.as_object_mut().unwrap().remove("notes");
        let r: Registry = serde_json::from_value(v).unwrap();
        assert_eq!(r.notes, None);
    }
}
