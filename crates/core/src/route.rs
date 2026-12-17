use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::attempt::Attempt;
use crate::candidate::Candidate;
use crate::canonical::{accepted_schema_version, seal};
use crate::decision_evidence::{assess, ConsideredAggregate, DecisionEvidence, Unqualified};
use crate::disqualification::{misbound_disqualifications, Disqualification};
use crate::execution_tier::ExecutionTier;
use crate::freshness::{self, RouteFacts, RouteFreshness};
use crate::money::declared;
use crate::plan::{
    in_force_ids, ladder, plan_next, singles, tier_status, tiers_considered, Plan, SkipReason,
    SkippedTier,
};
use crate::policy::Policy;
use crate::qos::{qos_gate, QosGateResult};
use crate::registry::{Issue, Model, Registry};
use crate::task::Task;
use crate::tier::Tier;
use crate::utc::UtcInstant;

pub const ROUTE_V1: &str = "tier-drop.route/1";
pub const ROUTE_SCHEMA_VERSION: &str = ROUTE_V1;
pub const ROUTE_RECORD_V1: &str = "tier-drop.route_record/1";
pub const ROUTE_RECORD_V2: &str = "tier-drop.route_record/2";
pub const ROUTE_RECORD_V3: &str = "tier-drop.route_record/3";
pub const ROUTE_RECORD_V4: &str = "tier-drop.route_record/4";
pub const ROUTE_RECORD_SCHEMA_VERSION: &str = ROUTE_RECORD_V1;
pub const ROUTE_INPUTS_V1: &str = "tier-drop.route_inputs/1";
pub const BASIS_POINTS_MAX: u16 = 10_000;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "u64", into = "u16")]
pub struct BasisPoints(u16);

impl BasisPoints {
    pub fn get(self) -> u16 {
        self.0
    }

    pub fn at(field: &str, value: u64) -> Result<BasisPoints, String> {
        BasisPoints::try_from(value).map_err(|e| format!("{field}: {e}"))
    }
}

impl TryFrom<u64> for BasisPoints {
    type Error = String;

    fn try_from(value: u64) -> Result<BasisPoints, String> {
        match u16::try_from(value) {
            Ok(bp) if bp <= BASIS_POINTS_MAX => Ok(BasisPoints(bp)),
            Ok(_) | Err(_) => Err(format!(
                "{value} basis points is above {BASIS_POINTS_MAX}; a probability in basis points is an integer from 0 to {BASIS_POINTS_MAX}"
            )),
        }
    }
}

impl From<BasisPoints> for u16 {
    fn from(bp: BasisPoints) -> u16 {
        bp.0
    }
}

fn core_success_bp<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BasisPoints, D::Error> {
    let value = u64::deserialize(deserializer)?;
    BasisPoints::at("probe.core_success_bp", value).map_err(serde::de::Error::custom)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskTag {
    ExactChangeSpecified,
    GreenfieldArchitecture,
    FormalSpecification,
    FormalVerification,
    SecurityCriticalCore,
}

impl TaskTag {
    pub const ALL: [TaskTag; 5] = [
        TaskTag::ExactChangeSpecified,
        TaskTag::GreenfieldArchitecture,
        TaskTag::FormalSpecification,
        TaskTag::FormalVerification,
        TaskTag::SecurityCriticalCore,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TaskTag::ExactChangeSpecified => "exact_change_specified",
            TaskTag::GreenfieldArchitecture => "greenfield_architecture",
            TaskTag::FormalSpecification => "formal_specification",
            TaskTag::FormalVerification => "formal_verification",
            TaskTag::SecurityCriticalCore => "security_critical_core",
        }
    }

    pub fn frontier_trigger(self) -> Option<Trigger> {
        match self {
            TaskTag::ExactChangeSpecified => None,
            TaskTag::GreenfieldArchitecture => Some(Trigger::TagGreenfieldArchitecture),
            TaskTag::FormalSpecification => Some(Trigger::TagFormalSpecification),
            TaskTag::FormalVerification => Some(Trigger::TagFormalVerification),
            TaskTag::SecurityCriticalCore => Some(Trigger::TagSecurityCriticalCore),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StaticMetrics {
    pub named_file_count: u32,
    pub dependency_fan_out: u32,
    pub tags: Vec<TaskTag>,
}

impl StaticMetrics {
    pub fn has(&self, tag: TaskTag) -> bool {
        self.tags.contains(&tag)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
pub struct ProbeId(String);

impl ProbeId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ProbeId {
    type Error = String;

    fn try_from(id: String) -> Result<ProbeId, String> {
        if id.trim().is_empty() {
            Err(
                "probe.probe_id is empty; name the probe model's registry or harness id"
                    .to_string(),
            )
        } else {
            Ok(ProbeId(id))
        }
    }
}

impl From<ProbeId> for String {
    fn from(id: ProbeId) -> String {
        id.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrefillProbe {
    pub probe_id: ProbeId,
    #[serde(deserialize_with = "core_success_bp")]
    pub core_success_bp: BasisPoints,
}

fn accepted_route_inputs_version<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    accepted_schema_version(deserializer, &[ROUTE_INPUTS_V1])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreDispatchInputs {
    #[serde(deserialize_with = "accepted_route_inputs_version")]
    pub schema_version: String,
    #[serde(default)]
    pub static_metrics: Option<StaticMetrics>,
    #[serde(default)]
    pub probe: Option<PrefillProbe>,
}

impl PreDispatchInputs {
    pub fn supplied(&self) -> bool {
        self.static_metrics.is_some() || self.probe.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    TierDropGate,
    PreDispatchExtreme,
    DispatchToOutrider,
    PostOutriderRoute,
}

impl Stage {
    pub const ALL: [Stage; 4] = [
        Stage::TierDropGate,
        Stage::PreDispatchExtreme,
        Stage::DispatchToOutrider,
        Stage::PostOutriderRoute,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Stage::TierDropGate => "tier_drop_gate",
            Stage::PreDispatchExtreme => "pre_dispatch_extreme",
            Stage::DispatchToOutrider => "dispatch_to_outrider",
            Stage::PostOutriderRoute => "post_outrider_route",
        }
    }

    pub fn allows(self, tier: AssignedTier, triggers: &[String]) -> bool {
        self.allowed_tiers().contains(&tier) || self.allows_by_move_up(tier, triggers)
    }

    fn allows_by_move_up(self, tier: AssignedTier, triggers: &[String]) -> bool {
        let moved_up_from_flash = Trigger::AssignedTierEmptyMovedUp {
            tier: ExecutionTier::Flash,
        }
        .render();
        self == Stage::PreDispatchExtreme
            && tier == AssignedTier::Core
            && triggers.contains(&moved_up_from_flash)
    }

    pub fn allowed_tiers(self) -> &'static [AssignedTier] {
        match self {
            Stage::TierDropGate => &[AssignedTier::System1, AssignedTier::SpecializedSlm],
            Stage::PreDispatchExtreme => &[
                AssignedTier::Flash,
                AssignedTier::Frontier,
                AssignedTier::FrontierElite,
            ],
            Stage::DispatchToOutrider => &[AssignedTier::OutriderScout],
            Stage::PostOutriderRoute => &[
                AssignedTier::Flash,
                AssignedTier::Core,
                AssignedTier::Frontier,
                AssignedTier::FrontierElite,
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum AssignedTier {
    #[serde(rename = "system-1")]
    System1,
    #[serde(rename = "specialized-slm")]
    SpecializedSlm,
    #[serde(rename = "flash")]
    Flash,
    #[serde(rename = "core")]
    Core,
    #[serde(rename = "frontier")]
    Frontier,
    #[serde(rename = "frontier-elite")]
    FrontierElite,
    #[serde(rename = "outrider-scout")]
    OutriderScout,
}

impl AssignedTier {
    pub const ALL: [AssignedTier; 7] = [
        AssignedTier::System1,
        AssignedTier::SpecializedSlm,
        AssignedTier::Flash,
        AssignedTier::Core,
        AssignedTier::Frontier,
        AssignedTier::FrontierElite,
        AssignedTier::OutriderScout,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AssignedTier::System1 => "system-1",
            AssignedTier::SpecializedSlm => "specialized-slm",
            AssignedTier::Flash => "flash",
            AssignedTier::Core => "core",
            AssignedTier::Frontier => "frontier",
            AssignedTier::FrontierElite => "frontier-elite",
            AssignedTier::OutriderScout => "outrider-scout",
        }
    }

    pub fn is_llm(self) -> bool {
        match self {
            AssignedTier::System1 | AssignedTier::SpecializedSlm => false,
            AssignedTier::Flash
            | AssignedTier::Core
            | AssignedTier::Frontier
            | AssignedTier::FrontierElite
            | AssignedTier::OutriderScout => true,
        }
    }
}

impl From<ExecutionTier> for AssignedTier {
    fn from(tier: ExecutionTier) -> AssignedTier {
        match tier {
            ExecutionTier::System1 => AssignedTier::System1,
            ExecutionTier::SpecializedSlm => AssignedTier::SpecializedSlm,
            ExecutionTier::Flash => AssignedTier::Flash,
            ExecutionTier::Core => AssignedTier::Core,
            ExecutionTier::Frontier => AssignedTier::Frontier,
            ExecutionTier::FrontierElite => AssignedTier::FrontierElite,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TierDropProof {
    pub system_1_exclusion: Option<String>,
    pub specialized_slm_exclusion: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub schema_version: String,
    pub stage: Stage,
    pub assigned_tier: AssignedTier,
    pub requires_approval: bool,
    pub tier_drop_proof: TierDropProof,
    pub handoff_context: Option<String>,
    pub triggers: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum Trigger {
    #[serde(rename = "system_1_open")]
    System1Open,
    #[serde(rename = "system_1_awaits_disqualification")]
    System1AwaitsDisqualification,
    #[serde(rename = "specialized_slm_open")]
    SpecializedSlmOpen,
    #[serde(rename = "specialized_slm_awaits_disqualification")]
    SpecializedSlmAwaitsDisqualification,
    #[serde(rename = "pre_llm_tiers_excluded")]
    PreLlmTiersExcluded,
    #[serde(rename = "no_stage_1_inputs")]
    NoStage1Inputs,
    #[serde(rename = "tag_greenfield_architecture")]
    TagGreenfieldArchitecture,
    #[serde(rename = "tag_formal_specification")]
    TagFormalSpecification,
    #[serde(rename = "tag_formal_verification")]
    TagFormalVerification,
    #[serde(rename = "tag_security_critical_core")]
    TagSecurityCriticalCore,
    #[serde(rename = "probe_core_near_zero")]
    ProbeCoreNearZero { core_success_bp: BasisPoints },
    #[serde(rename = "single_named_file")]
    SingleNamedFile,
    #[serde(rename = "zero_fan_out")]
    ZeroFanOut,
    #[serde(rename = "exact_change_specified")]
    ExactChangeSpecified,
    #[serde(rename = "not_extreme")]
    NotExtreme,
    #[serde(rename = "assigned_tier_empty_moved_up")]
    AssignedTierEmptyMovedUp { tier: ExecutionTier },
}

impl Trigger {
    pub fn as_str(self) -> &'static str {
        match self {
            Trigger::System1Open => "system_1_open",
            Trigger::System1AwaitsDisqualification => "system_1_awaits_disqualification",
            Trigger::SpecializedSlmOpen => "specialized_slm_open",
            Trigger::SpecializedSlmAwaitsDisqualification => {
                "specialized_slm_awaits_disqualification"
            }
            Trigger::PreLlmTiersExcluded => "pre_llm_tiers_excluded",
            Trigger::NoStage1Inputs => "no_stage_1_inputs",
            Trigger::TagGreenfieldArchitecture => "tag_greenfield_architecture",
            Trigger::TagFormalSpecification => "tag_formal_specification",
            Trigger::TagFormalVerification => "tag_formal_verification",
            Trigger::TagSecurityCriticalCore => "tag_security_critical_core",
            Trigger::ProbeCoreNearZero { .. } => "probe_core_near_zero",
            Trigger::SingleNamedFile => "single_named_file",
            Trigger::ZeroFanOut => "zero_fan_out",
            Trigger::ExactChangeSpecified => "exact_change_specified",
            Trigger::NotExtreme => "not_extreme",
            Trigger::AssignedTierEmptyMovedUp { .. } => "assigned_tier_empty_moved_up",
        }
    }

    pub fn render(self) -> String {
        match self {
            Trigger::ProbeCoreNearZero { core_success_bp } => {
                format!(
                    "{}: core_success_bp={}",
                    self.as_str(),
                    core_success_bp.get()
                )
            }
            Trigger::AssignedTierEmptyMovedUp { tier } => {
                format!("{}: {}", self.as_str(), tier.as_str())
            }
            Trigger::System1Open
            | Trigger::System1AwaitsDisqualification
            | Trigger::SpecializedSlmOpen
            | Trigger::SpecializedSlmAwaitsDisqualification
            | Trigger::PreLlmTiersExcluded
            | Trigger::NoStage1Inputs
            | Trigger::TagGreenfieldArchitecture
            | Trigger::TagFormalSpecification
            | Trigger::TagFormalVerification
            | Trigger::TagSecurityCriticalCore
            | Trigger::SingleNamedFile
            | Trigger::ZeroFanOut
            | Trigger::ExactChangeSpecified
            | Trigger::NotExtreme => self.as_str().to_string(),
        }
    }

    pub fn first_record_version(self) -> &'static str {
        match self {
            Trigger::System1Open
            | Trigger::System1AwaitsDisqualification
            | Trigger::SpecializedSlmOpen
            | Trigger::SpecializedSlmAwaitsDisqualification
            | Trigger::PreLlmTiersExcluded
            | Trigger::NoStage1Inputs => ROUTE_RECORD_V1,
            Trigger::TagGreenfieldArchitecture
            | Trigger::TagFormalSpecification
            | Trigger::TagFormalVerification
            | Trigger::TagSecurityCriticalCore
            | Trigger::ProbeCoreNearZero { .. }
            | Trigger::SingleNamedFile
            | Trigger::ZeroFanOut
            | Trigger::ExactChangeSpecified
            | Trigger::NotExtreme
            | Trigger::AssignedTierEmptyMovedUp { .. } => ROUTE_RECORD_V4,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TierStatus {
    Open { candidates: Vec<Candidate> },
    AwaitingDisqualification,
    Excluded { reason: SkipReason, detail: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stage0Status {
    Open,
    AwaitingDisqualification,
    Excluded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DecisionEvidenceExclusion {
    DecisionEvidenceNotQualified,
    DecisionEvidenceMissing,
}

impl DecisionEvidenceExclusion {
    pub fn as_str(self) -> &'static str {
        match self {
            DecisionEvidenceExclusion::DecisionEvidenceNotQualified => {
                "decision_evidence_not_qualified"
            }
            DecisionEvidenceExclusion::DecisionEvidenceMissing => "decision_evidence_missing",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ExclusionCause {
    Skip(SkipReason),
    DecisionEvidence(DecisionEvidenceExclusion),
}

impl ExclusionCause {
    pub fn as_str(self) -> &'static str {
        match self {
            ExclusionCause::Skip(reason) => reason.as_str(),
            ExclusionCause::DecisionEvidence(exclusion) => exclusion.as_str(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Stage0Reason(pub Option<ExclusionCause>);

impl Stage0Reason {
    pub fn is_some(&self) -> bool {
        self.0.is_some()
    }

    pub fn cause(&self) -> Option<ExclusionCause> {
        self.0
    }
}

impl PartialEq<Option<SkipReason>> for Stage0Reason {
    fn eq(&self, other: &Option<SkipReason>) -> bool {
        self.0 == other.map(ExclusionCause::Skip)
    }
}

impl PartialEq<Option<ExclusionCause>> for Stage0Reason {
    fn eq(&self, other: &Option<ExclusionCause>) -> bool {
        self.0 == *other
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stage0Entry {
    pub tier: Tier,
    pub status: Stage0Status,
    pub reason: Stage0Reason,
    pub detail: String,
}

impl Stage0Entry {
    fn of(tier: Tier, status: &TierStatus) -> Stage0Entry {
        match status {
            TierStatus::Open { .. } => Stage0Entry {
                tier,
                status: Stage0Status::Open,
                reason: Stage0Reason(None),
                detail: String::new(),
            },
            TierStatus::AwaitingDisqualification => Stage0Entry {
                tier,
                status: Stage0Status::AwaitingDisqualification,
                reason: Stage0Reason(None),
                detail: format!(
                    "every single and composition of tier {} has an attempt and no disqualification is in force",
                    tier.as_str()
                ),
            },
            TierStatus::Excluded { reason, detail } => Stage0Entry {
                tier,
                status: Stage0Status::Excluded,
                reason: Stage0Reason(Some(ExclusionCause::Skip(*reason))),
                detail: detail.clone(),
            },
        }
    }

    fn proof(&self) -> Option<String> {
        match (self.status, self.reason.cause()) {
            (Stage0Status::Excluded, Some(cause)) => Some(format!(
                "{}: {}: {}",
                self.tier.as_str(),
                cause.as_str(),
                self.detail
            )),
            (Stage0Status::Excluded, None)
            | (Stage0Status::Open, _)
            | (Stage0Status::AwaitingDisqualification, _) => None,
        }
    }
}

enum Stage0Outcome {
    Tier(TierStatus),
    EvidenceExcluded {
        cause: DecisionEvidenceExclusion,
        detail: String,
    },
}

impl Stage0Outcome {
    fn entry(&self, tier: Tier) -> Stage0Entry {
        match self {
            Stage0Outcome::Tier(status) => Stage0Entry::of(tier, status),
            Stage0Outcome::EvidenceExcluded { cause, detail } => Stage0Entry {
                tier,
                status: Stage0Status::Excluded,
                reason: Stage0Reason(Some(ExclusionCause::DecisionEvidence(*cause))),
                detail: detail.clone(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionEvidenceReport {
    pub sha256: Option<String>,
    pub considered: Vec<ConsideredAggregate>,
}

struct EvidenceGate {
    report: DecisionEvidenceReport,
    cause: DecisionEvidenceExclusion,
    unqualified: Vec<Unqualified>,
}

fn decision_models<'r>(task: &Task, registry: &'r Registry) -> Vec<&'r Model> {
    registry
        .models
        .iter()
        .filter(|m| {
            m.tier == Tier::SystemOne
                && task.shape.is_decision()
                && m.fits(task)
                && !m.is_deterministic_tool()
        })
        .collect()
}

fn evidence_gate(
    task: &Task,
    registry: &Registry,
    policy: &Policy,
    evidence: Option<&DecisionEvidence>,
) -> Option<EvidenceGate> {
    let de_policy = policy.decision_evidence();
    let models = decision_models(task, registry);
    match evidence {
        Some(evidence) => {
            let assessment = assess(&models, &task.family, evidence, &de_policy);
            Some(EvidenceGate {
                report: DecisionEvidenceReport {
                    sha256: Some(evidence.sha256.clone()),
                    considered: assessment.considered,
                },
                cause: DecisionEvidenceExclusion::DecisionEvidenceNotQualified,
                unqualified: assessment.unqualified,
            })
        }
        None if de_policy.required => Some(EvidenceGate {
            report: DecisionEvidenceReport {
                sha256: None,
                considered: Vec::new(),
            },
            cause: DecisionEvidenceExclusion::DecisionEvidenceMissing,
            unqualified: models
                .iter()
                .map(|m| Unqualified {
                    model_id: m.id.clone(),
                    detail: format!(
                        "{}: decision_evidence.required is true and no decision evidence was supplied",
                        m.id
                    ),
                })
                .collect(),
        }),
        None => None,
    }
}

fn system_one_outcome(
    registry: &Registry,
    evidence: Option<&EvidenceGate>,
    status: TierStatus,
    status_on: impl Fn(&Registry) -> TierStatus,
) -> Stage0Outcome {
    let Some(evidence) = evidence else {
        return Stage0Outcome::Tier(status);
    };
    if evidence.unqualified.is_empty() || matches!(status, TierStatus::Excluded { .. }) {
        return Stage0Outcome::Tier(status);
    }
    let kept = without_unqualified(registry, &evidence.unqualified);
    let detail = evidence
        .unqualified
        .iter()
        .map(|u| u.detail.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    match status_on(&kept) {
        TierStatus::Excluded {
            reason: SkipReason::NoProvisionedCandidates,
            ..
        } => Stage0Outcome::EvidenceExcluded {
            cause: evidence.cause,
            detail,
        },
        TierStatus::Excluded {
            reason,
            detail: rest,
        } => Stage0Outcome::EvidenceExcluded {
            cause: evidence.cause,
            detail: format!("{detail}; the models left: {}: {rest}", reason.as_str()),
        },
        kept_status => Stage0Outcome::Tier(kept_status),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RouteDecision {
    pub route: Route,
    pub engine_tier: Option<Tier>,
    pub candidates: Vec<Candidate>,
    pub stage0: Vec<Stage0Entry>,
    pub triggers: Vec<Trigger>,
    pub decision_evidence: Option<DecisionEvidenceReport>,
    pub freshness: Option<RouteFreshness>,
    pub pre_dispatch: Option<PreDispatchInputs>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RouteEvidence<'a> {
    pub decision_evidence: Option<&'a DecisionEvidence>,
    pub routes: Option<&'a RouteFacts>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RouteOutcome {
    Routed(Box<RouteDecision>),
    Refused {
        issues: Vec<Issue>,
        skipped: Vec<SkippedTier>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RouteInputs {
    pub task_sha256: String,
    pub registry_sha256: String,
    pub policy_sha256: String,
    pub disqualification_ids: Vec<String>,
    pub attempt_ids: Vec<String>,
    #[serde(
        default,
        deserialize_with = "declared",
        skip_serializing_if = "Option::is_none"
    )]
    pub decision_evidence_sha256: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_inputs: Option<PreDispatchInputs>,
}

fn sorted_unique(ids: impl Iterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = ids.collect();
    v.sort();
    v.dedup();
    v
}

impl RouteInputs {
    pub fn of(
        task: &Task,
        registry: &Registry,
        policy: &Policy,
        disqualifications: &[Disqualification],
        attempts: &[Attempt],
    ) -> RouteInputs {
        RouteInputs {
            task_sha256: seal(task),
            registry_sha256: seal(registry),
            policy_sha256: seal(policy),
            disqualification_ids: sorted_unique(
                disqualifications
                    .iter()
                    .map(|d| d.disqualification_id.clone()),
            ),
            attempt_ids: sorted_unique(
                attempts
                    .iter()
                    .filter(|a| a.task_id == task.task_id)
                    .map(|a| a.attempt_id.clone()),
            ),
            decision_evidence_sha256: None,
            route_inputs: None,
        }
    }

    pub fn sha256(&self) -> String {
        seal(self)
    }
}

fn accepted_route_record_version<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<String, D::Error> {
    accepted_schema_version(
        deserializer,
        &[
            ROUTE_RECORD_V1,
            ROUTE_RECORD_V2,
            ROUTE_RECORD_V3,
            ROUTE_RECORD_V4,
        ],
    )
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RouteRecord {
    pub schema_version: String,
    pub route_id: String,
    pub task_id: String,
    pub family: String,
    pub route: Route,
    pub engine_tier: Option<Tier>,
    pub candidates: Vec<Candidate>,
    pub stage0: Vec<Stage0Entry>,
    pub triggers: Vec<Trigger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_evidence: Option<Vec<ConsideredAggregate>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freshness: Option<RouteFreshness>,
    pub inputs: RouteInputs,
    pub inputs_sha256: String,
    pub decided_at: String,
    #[serde(default)]
    pub record_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RouteRecordFile {
    #[serde(deserialize_with = "accepted_route_record_version")]
    schema_version: String,
    route_id: String,
    task_id: String,
    family: String,
    route: Route,
    engine_tier: Option<Tier>,
    candidates: Vec<Candidate>,
    stage0: Vec<Stage0Entry>,
    triggers: Vec<Trigger>,
    #[serde(default)]
    decision_evidence: Option<Vec<ConsideredAggregate>>,
    #[serde(default)]
    freshness: Option<RouteFreshness>,
    inputs: RouteInputs,
    inputs_sha256: String,
    decided_at: String,
    #[serde(default)]
    record_sha256: String,
}

impl TryFrom<RouteRecordFile> for RouteRecord {
    type Error = String;

    fn try_from(f: RouteRecordFile) -> Result<RouteRecord, String> {
        let carried = [
            f.decision_evidence.is_some().then_some("decision_evidence"),
            f.inputs
                .decision_evidence_sha256
                .is_some()
                .then_some("inputs.decision_evidence_sha256"),
        ];
        let carried: Vec<&str> = carried.into_iter().flatten().collect();
        let version = f.schema_version.as_str();
        if version == ROUTE_RECORD_V1 && !carried.is_empty() {
            return Err(format!(
                "a {ROUTE_RECORD_V1} record cannot carry {}; those fields belong to {ROUTE_RECORD_V2}",
                carried.join(" or ")
            ));
        }
        if version == ROUTE_RECORD_V2 && carried.len() != 2 {
            return Err(format!(
                "a {ROUTE_RECORD_V2} record requires decision_evidence and inputs.decision_evidence_sha256 (a sha256 or null); a {ROUTE_RECORD_V1} record carries neither"
            ));
        }
        if (version == ROUTE_RECORD_V3 || version == ROUTE_RECORD_V4) && carried.len() == 1 {
            return Err(format!(
                "a {version} record carries decision_evidence and inputs.decision_evidence_sha256 together or neither; it carries only {}",
                carried.join("")
            ));
        }
        match (version, f.freshness.is_some()) {
            (ROUTE_RECORD_V3, false) => {
                return Err(format!(
                    "a {ROUTE_RECORD_V3} record requires freshness; an older record carries none"
                ))
            }
            (ROUTE_RECORD_V1 | ROUTE_RECORD_V2, true) => {
                return Err(format!(
                    "a {version} record cannot carry freshness; it belongs to {ROUTE_RECORD_V3}"
                ))
            }
            _ => {}
        }
        let stage_1: Vec<String> = f
            .triggers
            .iter()
            .filter(|t| t.first_record_version() == ROUTE_RECORD_V4)
            .map(|t| t.as_str().to_string())
            .collect();
        match (version, f.inputs.route_inputs.is_some()) {
            (ROUTE_RECORD_V4, false) => {
                return Err(format!(
                    "a {ROUTE_RECORD_V4} record requires inputs.route_inputs ({ROUTE_INPUTS_V1}); a {ROUTE_RECORD_V3} or older record carries none"
                ))
            }
            (ROUTE_RECORD_V1 | ROUTE_RECORD_V2 | ROUTE_RECORD_V3, true) => {
                return Err(format!(
                    "a {version} record cannot carry inputs.route_inputs; it belongs to {ROUTE_RECORD_V4}"
                ))
            }
            (ROUTE_RECORD_V1 | ROUTE_RECORD_V2 | ROUTE_RECORD_V3, false) if !stage_1.is_empty() => {
                return Err(format!(
                    "a {version} record cannot hold the triggers {}; they belong to {ROUTE_RECORD_V4}",
                    stage_1.join(", ")
                ))
            }
            _ => {}
        }
        Ok(RouteRecord {
            schema_version: f.schema_version,
            route_id: f.route_id,
            task_id: f.task_id,
            family: f.family,
            route: f.route,
            engine_tier: f.engine_tier,
            candidates: f.candidates,
            stage0: f.stage0,
            triggers: f.triggers,
            decision_evidence: f.decision_evidence,
            freshness: f.freshness,
            inputs: f.inputs,
            inputs_sha256: f.inputs_sha256,
            decided_at: f.decided_at,
            record_sha256: f.record_sha256,
        })
    }
}

impl<'de> Deserialize<'de> for RouteRecord {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let file = RouteRecordFile::deserialize(deserializer)?;
        RouteRecord::try_from(file).map_err(serde::de::Error::custom)
    }
}

impl RouteRecord {
    pub fn new(
        task: &Task,
        decision: &RouteDecision,
        mut inputs: RouteInputs,
        decided_at: &str,
    ) -> RouteRecord {
        inputs.decision_evidence_sha256 = decision
            .decision_evidence
            .as_ref()
            .map(|report| report.sha256.clone());
        inputs.route_inputs = decision.pre_dispatch.clone();
        let schema_version = match (
            &decision.pre_dispatch,
            &decision.freshness,
            &decision.decision_evidence,
        ) {
            (Some(_), _, _) => ROUTE_RECORD_V4,
            (None, Some(_), _) => ROUTE_RECORD_V3,
            (None, None, Some(_)) => ROUTE_RECORD_V2,
            (None, None, None) => ROUTE_RECORD_V1,
        };
        let inputs_sha256 = inputs.sha256();
        let mut record = RouteRecord {
            schema_version: schema_version.to_string(),
            route_id: format!("rt-{}", &inputs_sha256[..16]),
            task_id: task.task_id.clone(),
            family: task.family.clone(),
            route: decision.route.clone(),
            engine_tier: decision.engine_tier,
            candidates: decision.candidates.clone(),
            stage0: decision.stage0.clone(),
            triggers: decision.triggers.clone(),
            decision_evidence: decision
                .decision_evidence
                .as_ref()
                .map(|report| report.considered.clone()),
            freshness: decision.freshness.clone(),
            inputs,
            inputs_sha256,
            decided_at: decided_at.to_string(),
            record_sha256: String::new(),
        };
        record.record_sha256 = seal(&record);
        record
    }
}

fn issue(code: &str, message: String) -> Issue {
    Issue {
        code: code.to_string(),
        message,
    }
}

fn present(proof: &Option<String>) -> bool {
    proof.as_deref().is_some_and(|s| !s.is_empty())
}

pub fn validate_route(route: &Route) -> Vec<Issue> {
    let mut issues = Vec::new();
    if route.schema_version != ROUTE_V1 {
        issues.push(issue(
            "route_schema_version_unsupported",
            format!(
                "route schema_version `{}` is not accepted; this build reads {ROUTE_V1}",
                route.schema_version
            ),
        ));
    }
    let tier = route.assigned_tier;
    let proof = &route.tier_drop_proof;
    let fields = [
        ("system_1_exclusion", &proof.system_1_exclusion),
        (
            "specialized_slm_exclusion",
            &proof.specialized_slm_exclusion,
        ),
    ];
    if tier.is_llm() {
        for (field, value) in fields {
            if !present(value) {
                issues.push(issue(
                    "tier_drop_proof_missing",
                    format!(
                        "assigned_tier `{}` is an LLM tier; tier_drop_proof.{field} must be non-null and non-empty",
                        tier.as_str()
                    ),
                ));
            }
        }
    }
    let must_be_null: &[&str] = match tier {
        AssignedTier::System1 => &["system_1_exclusion", "specialized_slm_exclusion"],
        AssignedTier::SpecializedSlm => &["specialized_slm_exclusion"],
        AssignedTier::Flash
        | AssignedTier::Core
        | AssignedTier::Frontier
        | AssignedTier::FrontierElite
        | AssignedTier::OutriderScout => &[],
    };
    let unexpected: Vec<&str> = fields
        .iter()
        .filter(|(field, value)| must_be_null.contains(field) && value.is_some())
        .map(|(field, _)| *field)
        .collect();
    if !unexpected.is_empty() {
        issues.push(issue(
            "tier_drop_proof_unexpected",
            format!(
                "assigned_tier `{}` needs tier_drop_proof.{} null",
                tier.as_str(),
                unexpected.join(" and tier_drop_proof.")
            ),
        ));
    }
    let allowed = route.stage.allowed_tiers();
    if !route.stage.allows(tier, &route.triggers) {
        let exception = if route.stage == Stage::PreDispatchExtreme && tier == AssignedTier::Core {
            "; core is allowed there only with the trigger `assigned_tier_empty_moved_up: flash`"
        } else {
            ""
        };
        issues.push(issue(
            "stage_tier_mismatch",
            format!(
                "stage `{}` does not allow assigned_tier `{}`; it allows {}{exception}",
                route.stage.as_str(),
                tier.as_str(),
                allowed
                    .iter()
                    .map(|t| t.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
    if route.requires_approval && tier != AssignedTier::FrontierElite {
        issues.push(issue(
            "requires_approval_outside_frontier_elite",
            format!(
                "requires_approval is true only with frontier-elite; assigned_tier is `{}`",
                tier.as_str()
            ),
        ));
    }
    if route.handoff_context.is_some() && route.stage != Stage::PostOutriderRoute {
        issues.push(issue(
            "handoff_context_outside_post_outrider",
            format!(
                "handoff_context is non-null only with post_outrider_route; stage is `{}`",
                route.stage.as_str()
            ),
        ));
    }
    issues
}

fn system_1_exclusion_issues(route: &Route, stage0: &[Stage0Entry]) -> Vec<Issue> {
    if route.assigned_tier != AssignedTier::SpecializedSlm
        || present(&route.tier_drop_proof.system_1_exclusion)
    {
        return Vec::new();
    }
    let before_assigned = &stage0[..stage0.len().saturating_sub(1)];
    let excluded_first = before_assigned
        .iter()
        .any(|e| e.tier == Tier::SystemOne && e.status == Stage0Status::Excluded);
    if excluded_first {
        vec![issue(
            "system_1_exclusion_missing",
            "assigned_tier `specialized-slm` was reached after system_one was checked and excluded; tier_drop_proof.system_1_exclusion must name that exclusion".to_string(),
        )]
    } else {
        Vec::new()
    }
}

pub fn validate_route_record(record: &RouteRecord) -> Vec<Issue> {
    let mut issues = validate_route(&record.route);
    issues.extend(system_1_exclusion_issues(&record.route, &record.stage0));
    for (index, entry) in record.decision_evidence.iter().flatten().enumerate() {
        if entry.qualified != entry.why_not.is_empty() {
            issues.push(issue(
                "decision_evidence_entry_inconsistent",
                format!(
                    "decision_evidence[{index}] has qualified {} with why_not [{}]; qualified is true exactly when why_not is empty",
                    entry.qualified,
                    entry
                        .why_not
                        .iter()
                        .map(|w| w.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
    }
    issues
}

fn gate_triggers(tier: Tier) -> Option<(AssignedTier, Trigger, Trigger)> {
    match AssignedTier::from(ExecutionTier::default_for(tier)) {
        AssignedTier::System1 => Some((
            AssignedTier::System1,
            Trigger::System1Open,
            Trigger::System1AwaitsDisqualification,
        )),
        AssignedTier::SpecializedSlm => Some((
            AssignedTier::SpecializedSlm,
            Trigger::SpecializedSlmOpen,
            Trigger::SpecializedSlmAwaitsDisqualification,
        )),
        AssignedTier::Flash
        | AssignedTier::Core
        | AssignedTier::Frontier
        | AssignedTier::FrontierElite
        | AssignedTier::OutriderScout => None,
    }
}

fn proofs(stage0: &[Stage0Entry], pre_llm: &[(Tier, AssignedTier)]) -> TierDropProof {
    let system_1_exclusion = stage0
        .iter()
        .find(|e| e.tier == Tier::SystemOne)
        .and_then(Stage0Entry::proof);
    let slm_tiers: Vec<Tier> = pre_llm
        .iter()
        .filter(|(_, a)| *a == AssignedTier::SpecializedSlm)
        .map(|(t, _)| *t)
        .collect();
    let slm_proofs: Vec<String> = stage0
        .iter()
        .filter(|e| slm_tiers.contains(&e.tier))
        .filter_map(Stage0Entry::proof)
        .collect();
    let specialized_slm_exclusion = if !slm_tiers.is_empty() && slm_proofs.len() == slm_tiers.len()
    {
        Some(slm_proofs.join("; "))
    } else {
        None
    };
    TierDropProof {
        system_1_exclusion,
        specialized_slm_exclusion,
    }
}

fn finish(
    stage: Stage,
    assigned: AssignedTier,
    engine_tier: Option<Tier>,
    candidates: Vec<Candidate>,
    stage0: Vec<Stage0Entry>,
    triggers: Vec<Trigger>,
    tier_drop_proof: TierDropProof,
) -> RouteOutcome {
    let route = Route {
        schema_version: ROUTE_SCHEMA_VERSION.to_string(),
        stage,
        assigned_tier: assigned,
        requires_approval: false,
        tier_drop_proof,
        handoff_context: None,
        triggers: triggers.iter().map(|t| t.render()).collect(),
    };
    let mut issues = validate_route(&route);
    issues.extend(system_1_exclusion_issues(&route, &stage0));
    if !issues.is_empty() {
        return RouteOutcome::Refused {
            issues,
            skipped: Vec::new(),
        };
    }
    RouteOutcome::Routed(Box::new(RouteDecision {
        route,
        engine_tier,
        candidates,
        stage0,
        triggers,
        decision_evidence: None,
        freshness: None,
        pre_dispatch: None,
    }))
}

impl RouteOutcome {
    fn with_reports(
        self,
        report: Option<DecisionEvidenceReport>,
        freshness: Option<RouteFreshness>,
        pre_dispatch: Option<&PreDispatchInputs>,
    ) -> RouteOutcome {
        match self {
            RouteOutcome::Routed(mut decision) => {
                decision.decision_evidence = report;
                decision.freshness = freshness;
                decision.pre_dispatch = pre_dispatch.cloned();
                RouteOutcome::Routed(decision)
            }
            refused @ RouteOutcome::Refused { .. } => refused,
        }
    }
}

fn without_unqualified(registry: &Registry, unqualified: &[Unqualified]) -> Registry {
    let mut kept = registry.clone();
    kept.models
        .retain(|m| !unqualified.iter().any(|u| u.model_id == m.id));
    kept
}

fn evidence_excluded(entry: &Stage0Entry) -> bool {
    matches!(
        entry.reason.cause(),
        Some(ExclusionCause::DecisionEvidence(_))
    )
}

fn refused(issues: Vec<Issue>) -> RouteOutcome {
    RouteOutcome::Refused {
        issues,
        skipped: Vec::new(),
    }
}

pub fn route(
    task: &Task,
    registry: &Registry,
    disqualifications: &[Disqualification],
    attempts: &[Attempt],
    policy: &Policy,
    now: UtcInstant,
) -> RouteOutcome {
    route_with_evidence(
        task,
        registry,
        disqualifications,
        attempts,
        policy,
        RouteEvidence::default(),
        now,
    )
}

pub fn route_with_decision_evidence(
    task: &Task,
    registry: &Registry,
    disqualifications: &[Disqualification],
    attempts: &[Attempt],
    policy: &Policy,
    decision_evidence: Option<&DecisionEvidence>,
    now: UtcInstant,
) -> RouteOutcome {
    route_with_evidence(
        task,
        registry,
        disqualifications,
        attempts,
        policy,
        RouteEvidence {
            decision_evidence,
            routes: None,
        },
        now,
    )
}

pub fn route_with_evidence(
    task: &Task,
    registry: &Registry,
    disqualifications: &[Disqualification],
    attempts: &[Attempt],
    policy: &Policy,
    supplied: RouteEvidence<'_>,
    now: UtcInstant,
) -> RouteOutcome {
    route_with_inputs(
        task,
        registry,
        disqualifications,
        attempts,
        policy,
        supplied,
        None,
        now,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn route_with_inputs(
    task: &Task,
    registry: &Registry,
    disqualifications: &[Disqualification],
    attempts: &[Attempt],
    policy: &Policy,
    supplied: RouteEvidence<'_>,
    pre_dispatch: Option<&PreDispatchInputs>,
    now: UtcInstant,
) -> RouteOutcome {
    let misbound = misbound_disqualifications(disqualifications, task, registry);
    if !misbound.is_empty() {
        return refused(misbound);
    }
    let freshness = match supplied
        .routes
        .map(|facts| freshness::assess(registry, facts, policy, now))
        .transpose()
    {
        Ok(freshness) => freshness,
        Err(issues) => return refused(issues),
    };
    let gate = qos_gate(registry, task, policy);
    let tried: Vec<&Candidate> = attempts
        .iter()
        .filter(|a| a.task_id == task.task_id)
        .map(|a| &a.candidate)
        .collect();
    let evidence = evidence_gate(task, registry, policy, supplied.decision_evidence);
    let report = evidence.as_ref().map(|e| e.report.clone());
    let considered = tiers_considered(&ladder(task, registry, policy));
    let pre_llm: Vec<(Tier, AssignedTier, Trigger, Trigger)> = considered
        .into_iter()
        .filter_map(|t| gate_triggers(t).map(|(a, open, awaits)| (t, a, open, awaits)))
        .collect();
    let pre_llm_tiers: Vec<(Tier, AssignedTier)> =
        pre_llm.iter().map(|(t, a, _, _)| (*t, *a)).collect();
    let mut stage0 = Vec::new();
    for (tier, assigned, open, awaits) in pre_llm {
        let status = tier_status(
            task,
            registry,
            &gate,
            disqualifications,
            &tried,
            policy,
            tier,
        );
        let outcome = match tier {
            Tier::SystemOne => system_one_outcome(registry, evidence.as_ref(), status, |kept| {
                tier_status(
                    task,
                    kept,
                    &gate,
                    disqualifications,
                    &tried,
                    policy,
                    Tier::SystemOne,
                )
            }),
            Tier::Specialised | Tier::CheapGeneralist | Tier::Frontier | Tier::Tailored => {
                Stage0Outcome::Tier(status)
            }
        };
        stage0.push(outcome.entry(tier));
        let (candidates, trigger) = match outcome {
            Stage0Outcome::Tier(TierStatus::Excluded { .. })
            | Stage0Outcome::EvidenceExcluded { .. } => continue,
            Stage0Outcome::Tier(TierStatus::Open { candidates }) => (candidates, open),
            Stage0Outcome::Tier(TierStatus::AwaitingDisqualification) => (Vec::new(), awaits),
        };
        let proof = proofs(&stage0, &pre_llm_tiers);
        return finish(
            Stage::TierDropGate,
            assigned,
            Some(tier),
            candidates,
            stage0,
            vec![trigger],
            proof,
        )
        .with_reports(report, freshness, pre_dispatch);
    }
    let kept = match &evidence {
        Some(gate) if stage0.iter().any(evidence_excluded) => {
            Some(without_unqualified(registry, &gate.unqualified))
        }
        Some(_) | None => None,
    };
    if let Plan::Exhausted { skipped } = plan_next(
        task,
        kept.as_ref().unwrap_or(registry),
        disqualifications,
        attempts,
        policy,
        now,
    ) {
        let detail = skipped
            .iter()
            .map(|s| {
                stage0
                    .iter()
                    .filter(|e| e.tier == s.tier && evidence_excluded(e))
                    .find_map(Stage0Entry::proof)
                    .unwrap_or_else(|| {
                        format!("{}: {}: {}", s.tier.as_str(), s.reason.as_str(), s.detail)
                    })
            })
            .collect::<Vec<_>>()
            .join("; ");
        return RouteOutcome::Refused {
            issues: vec![issue(
                "ladder_exhausted",
                format!(
                    "no tier on the ladder is open for task {} in family {}, so there is no route: {detail}",
                    task.task_id, task.family
                ),
            )],
            skipped,
        };
    }
    let proof = proofs(&stage0, &pre_llm_tiers);
    let (assigned, extreme) = match pre_dispatch_extreme(pre_dispatch, policy) {
        PreDispatch::Outrider(trigger) => {
            return finish(
                Stage::DispatchToOutrider,
                AssignedTier::OutriderScout,
                None,
                Vec::new(),
                stage0,
                vec![Trigger::PreLlmTiersExcluded, trigger],
                proof,
            )
            .with_reports(report, freshness, pre_dispatch)
        }
        PreDispatch::Extreme { tier, triggers } => (tier, triggers),
    };
    let offer = Offer {
        task,
        registry,
        gate: &gate,
        disqualifications,
        tried: &tried,
        policy,
    };
    let mut moved = Vec::new();
    for (execution_tier, tier) in MOVE_UP.iter().skip_while(|(e, _)| *e != assigned) {
        let candidates = offer.candidates(*execution_tier, *tier);
        if candidates.is_empty() {
            moved.push(Trigger::AssignedTierEmptyMovedUp {
                tier: *execution_tier,
            });
            continue;
        }
        let mut triggers = vec![Trigger::PreLlmTiersExcluded];
        triggers.extend(extreme);
        triggers.extend(moved);
        return finish(
            Stage::PreDispatchExtreme,
            AssignedTier::from(*execution_tier),
            Some(*tier),
            candidates,
            stage0,
            triggers,
            proof,
        )
        .with_reports(report, freshness, pre_dispatch);
    }
    refused(vec![issue(
        "no_llm_candidate",
        format!(
            "the pre-dispatch filter assigned task {} in family {} to `{}` ({}), and no fitting, untried single is left at `{}` or above ({}); the route never moves down and never moves to frontier-elite, so there is no route",
            task.task_id,
            task.family,
            assigned.as_str(),
            extreme
                .iter()
                .map(|t| t.render())
                .collect::<Vec<_>>()
                .join(", "),
            assigned.as_str(),
            MOVE_UP
                .iter()
                .skip_while(|(e, _)| *e != assigned)
                .map(|(e, _)| e.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    )])
}

const MOVE_UP: [(ExecutionTier, Tier); 3] = [
    (ExecutionTier::Flash, Tier::CheapGeneralist),
    (ExecutionTier::Core, Tier::Frontier),
    (ExecutionTier::Frontier, Tier::Frontier),
];

enum PreDispatch {
    Extreme {
        tier: ExecutionTier,
        triggers: Vec<Trigger>,
    },
    Outrider(Trigger),
}

fn pre_dispatch_extreme(inputs: Option<&PreDispatchInputs>, policy: &Policy) -> PreDispatch {
    let Some(inputs) = inputs.filter(|i| i.supplied()) else {
        return PreDispatch::Outrider(Trigger::NoStage1Inputs);
    };
    let metrics = inputs.static_metrics.as_ref();
    let mut frontier: Vec<Trigger> = metrics
        .map(|m| {
            TaskTag::ALL
                .into_iter()
                .filter(|tag| m.has(*tag))
                .filter_map(TaskTag::frontier_trigger)
                .collect()
        })
        .unwrap_or_default();
    if let Some(probe) = &inputs.probe {
        if probe.core_success_bp <= policy.route().probe_core_near_zero_bp {
            frontier.push(Trigger::ProbeCoreNearZero {
                core_success_bp: probe.core_success_bp,
            });
        }
    }
    if !frontier.is_empty() {
        return PreDispatch::Extreme {
            tier: ExecutionTier::Frontier,
            triggers: frontier,
        };
    }
    match metrics {
        Some(m)
            if m.named_file_count == 1
                && m.dependency_fan_out == 0
                && m.has(TaskTag::ExactChangeSpecified) =>
        {
            PreDispatch::Extreme {
                tier: ExecutionTier::Flash,
                triggers: vec![
                    Trigger::SingleNamedFile,
                    Trigger::ZeroFanOut,
                    Trigger::ExactChangeSpecified,
                ],
            }
        }
        Some(_) | None => PreDispatch::Outrider(Trigger::NotExtreme),
    }
}

struct Offer<'a> {
    task: &'a Task,
    registry: &'a Registry,
    gate: &'a QosGateResult,
    disqualifications: &'a [Disqualification],
    tried: &'a [&'a Candidate],
    policy: &'a Policy,
}

impl Offer<'_> {
    fn candidates(&self, execution_tier: ExecutionTier, tier: Tier) -> Vec<Candidate> {
        if !in_force_ids(self.disqualifications, self.task, tier, self.registry).is_empty() {
            return Vec::new();
        }
        let models: Vec<&Model> = self
            .registry
            .models
            .iter()
            .filter(|m| {
                m.tier == tier
                    && m.effective_execution_tier() == execution_tier
                    && m.fits(self.task)
                    && self.gate.is_qualified(&m.id)
            })
            .collect();
        singles(&models, self.registry, self.policy)
            .into_iter()
            .filter(|c| !self.tried.contains(&c))
            .collect()
    }
}

fn ascii_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

pub fn emitted_json(route: &Route) -> String {
    ascii_escaped(&serde_json::to_string_pretty(route).unwrap_or_default())
}
