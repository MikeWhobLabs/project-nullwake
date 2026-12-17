//! Versioned prompt components for external policies (M3B).

use serde::{Deserialize, Serialize};

pub const SYSTEM_CONTRACT_VERSION: &str = "1.0.0";
pub const NEUTRAL_PROFILE_ID: &str = "neutral_synthetic";
pub const NEUTRAL_PROFILE_VERSION: &str = "1.0.0";

/// System contract: role, knowledge bounds, action vocabulary, prohibitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemContract {
    pub version: String,
    pub text: String,
}

impl SystemContract {
    pub fn default_v1() -> Self {
        Self {
            version: SYSTEM_CONTRACT_VERSION.to_string(),
            text: format!(
                "You are a simulated agent policy for Project Nullwake (system contract {SYSTEM_CONTRACT_VERSION}).\n\
                 - You receive a bounded observation only; inventing observations is forbidden.\n\
                 - You may propose wait, walk_to, stop, or none. You cannot mutate physical state directly.\n\
                 - Select only valid actions from the available set. Destinations must be finite and in-domain.\n\
                 - Echo the provided request_id. Respond with the required JSON schema only.\n\
                 - Rationale is diagnostic metadata, not scientific evidence."
            ),
        }
    }
}

/// Configurable behavioral profile (neutral synthetic only in M3B).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentProfile {
    pub profile_id: String,
    pub version: String,
    pub text: String,
}

impl AgentProfile {
    pub fn neutral_synthetic() -> Self {
        Self {
            profile_id: NEUTRAL_PROFILE_ID.to_string(),
            version: NEUTRAL_PROFILE_VERSION.to_string(),
            text: format!(
                "Agent profile `{NEUTRAL_PROFILE_ID}` v{NEUTRAL_PROFILE_VERSION}: \
                 synthetic neutral navigator. Prefer reaching configured goals via walk_to when safe. \
                 No historical personality. No claim of psychological validity."
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptBundle {
    pub system: SystemContract,
    pub profile: AgentProfile,
}

impl PromptBundle {
    pub fn neutral_default() -> Self {
        Self {
            system: SystemContract::default_v1(),
            profile: AgentProfile::neutral_synthetic(),
        }
    }
}
