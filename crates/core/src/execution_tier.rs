use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::tier::Tier;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum ExecutionTier {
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
}

impl ExecutionTier {
    pub const ALL: [ExecutionTier; 6] = [
        ExecutionTier::System1,
        ExecutionTier::SpecializedSlm,
        ExecutionTier::Flash,
        ExecutionTier::Core,
        ExecutionTier::Frontier,
        ExecutionTier::FrontierElite,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ExecutionTier::System1 => "system-1",
            ExecutionTier::SpecializedSlm => "specialized-slm",
            ExecutionTier::Flash => "flash",
            ExecutionTier::Core => "core",
            ExecutionTier::Frontier => "frontier",
            ExecutionTier::FrontierElite => "frontier-elite",
        }
    }

    pub fn allowed_for(tier: Tier) -> &'static [ExecutionTier] {
        match tier {
            Tier::SystemOne => &[ExecutionTier::System1],
            Tier::Specialised | Tier::Tailored => &[ExecutionTier::SpecializedSlm],
            Tier::CheapGeneralist => &[ExecutionTier::Flash],
            Tier::Frontier => &[
                ExecutionTier::Frontier,
                ExecutionTier::Core,
                ExecutionTier::FrontierElite,
            ],
        }
    }

    pub fn default_for(tier: Tier) -> ExecutionTier {
        match Self::allowed_for(tier) {
            [first, ..] => *first,
            [] => unreachable!("allowed_for lists at least one execution tier per tier"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModelKind {
    #[default]
    Model,
    DeterministicTool,
}

impl ModelKind {
    pub fn is_model(&self) -> bool {
        matches!(self, ModelKind::Model)
    }
}
