//! Versioned hypothesis records — lifecycle, not truth.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

pub const HYPOTHESIS_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HypothesisStatus {
    Proposed,
    PredictionLocked,
    UnderEvaluation,
    Revised,
    Withdrawn,
}

/// Whether the claimed mechanism can be executed by Nullwake's physics engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanismExecutability {
    /// Predictions may be obtained from authoritative SimulationEngine runs.
    FullyExecutable,
    /// Some predictions from engine; others authored.
    PartiallyExecutable {
        executable_parts: Vec<String>,
        authored_parts: Vec<String>,
    },
    /// Manually authored predictions only — must not claim engine calculation.
    AuthoredOnly { reason: String },
    /// Mechanism not representable; refuse false physics claims.
    Unsupported { reason: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssumptionLedger {
    pub required_assumptions: Vec<String>,
    #[serde(default)]
    pub shared_parameters: Vec<String>,
    #[serde(default)]
    pub fixed_before_evaluation: Vec<String>,
    #[serde(default)]
    pub adjustable_parameters: Vec<String>,
    #[serde(default)]
    pub post_hoc_modifications: Vec<String>,
    #[serde(default)]
    pub unsupported_mechanisms: Vec<String>,
    #[serde(default)]
    pub evidence_used_during_construction: Vec<String>,
}

impl Default for AssumptionLedger {
    fn default() -> Self {
        Self {
            required_assumptions: vec![],
            shared_parameters: vec![],
            fixed_before_evaluation: vec![],
            adjustable_parameters: vec![],
            post_hoc_modifications: vec![],
            unsupported_mechanisms: vec![],
            evidence_used_during_construction: vec![],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hypothesis {
    pub schema_version: String,
    pub hypothesis_id: String,
    pub description: String,
    pub claimed_mechanism: String,
    pub mechanism_executability: MechanismExecutability,
    pub status: HypothesisStatus,
    pub assumptions: AssumptionLedger,
    #[serde(default)]
    pub required_initial_conditions: Vec<String>,
    #[serde(default)]
    pub uncertainty_model_refs: Vec<String>,
    #[serde(default)]
    pub binding_refs: Vec<String>,
    #[serde(default)]
    pub evidence_refs: Vec<String>,
    #[serde(default)]
    pub prediction_set_ids: Vec<String>,
    #[serde(default)]
    pub known_exclusions: Vec<String>,
    #[serde(default)]
    pub applicability_conditions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revises: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl Hypothesis {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != HYPOTHESIS_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported hypothesis schema '{}'",
                self.schema_version
            )));
        }
        if self.hypothesis_id.trim().is_empty() || self.description.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "hypothesis_id and description required".into(),
            ));
        }
        if self.claimed_mechanism.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "claimed_mechanism required".into(),
            ));
        }
        if self.assumptions.required_assumptions.is_empty() {
            return Err(NullwakeError::Validation(
                "hypothesis requires ≥1 explicit assumption".into(),
            ));
        }
        match &self.mechanism_executability {
            MechanismExecutability::Unsupported { reason }
            | MechanismExecutability::AuthoredOnly { reason } => {
                if reason.trim().is_empty() {
                    return Err(NullwakeError::Validation(
                        "unsupported/authored mechanism requires reason".into(),
                    ));
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.digest = None;
        hash_json(&c)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.validate()?;
        self.digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn claims_engine_execution(&self) -> bool {
        matches!(
            self.mechanism_executability,
            MechanismExecutability::FullyExecutable
                | MechanismExecutability::PartiallyExecutable { .. }
        )
    }
}
