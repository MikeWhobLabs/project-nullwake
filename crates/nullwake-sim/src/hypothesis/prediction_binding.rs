//! Allowlisted prediction ↔ simulator-output extractors.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::output::SimulationResult;
use crate::resource::AllocationOutcome;

use super::prediction::ObservableKind;

pub const PREDICTION_BINDING_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllowedSimOutput {
    ResourceInitialQuantity,
    ResourceRemainingQuantity,
    SuccessfulAllocationOccurred,
    FirstSuccessfulAllocationAgent,
    AcquisitionAttemptCount { agent_id: String },
    AnyAcquisitionAttempt,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PredictionBinding {
    pub schema_version: String,
    pub binding_id: String,
    pub prediction_id: String,
    pub output: AllowedSimOutput,
    pub observable: ObservableKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporal_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl PredictionBinding {
    pub fn validate(&self) -> Result<()> {
        if self.binding_id.trim().is_empty() || self.prediction_id.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "binding_id and prediction_id required".into(),
            ));
        }
        Ok(())
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.validate()?;
        let mut c = self.clone();
        c.digest = None;
        self.digest = Some(hash_json(&c)?);
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractedObservation {
    Numeric { value: f64 },
    Boolean { value: bool },
    Category { label: String },
    Missing { reason: String },
}

/// Extract an allowlisted observation from an authoritative simulation result.
/// Does not infer acquisition attempts from zero allocation alone.
pub fn extract_observation(
    result: &SimulationResult,
    output: AllowedSimOutput,
) -> Result<ExtractedObservation> {
    match output {
        AllowedSimOutput::ResourceInitialQuantity => {
            let q = result
                .resource_state
                .resources
                .first()
                .map(|r| r.initial_quantity as f64)
                .ok_or_else(|| NullwakeError::Validation("no resource in result".into()))?;
            Ok(ExtractedObservation::Numeric { value: q })
        }
        AllowedSimOutput::ResourceRemainingQuantity => {
            let q = result
                .resource_state
                .resources
                .first()
                .map(|r| r.available_quantity as f64)
                .ok_or_else(|| NullwakeError::Validation("no resource in result".into()))?;
            Ok(ExtractedObservation::Numeric { value: q })
        }
        AllowedSimOutput::SuccessfulAllocationOccurred => {
            let ok = result
                .resource_events
                .iter()
                .any(|e| e.outcome == AllocationOutcome::Allocated && e.allocated_quantity > 0);
            Ok(ExtractedObservation::Boolean { value: ok })
        }
        AllowedSimOutput::FirstSuccessfulAllocationAgent => {
            let agent = result
                .resource_events
                .iter()
                .find(|e| e.outcome == AllocationOutcome::Allocated && e.allocated_quantity > 0)
                .map(|e| e.agent_id.clone());
            match agent {
                Some(label) => Ok(ExtractedObservation::Category { label }),
                None => Ok(ExtractedObservation::Missing {
                    reason: "no successful allocation event".into(),
                }),
            }
        }
        AllowedSimOutput::AcquisitionAttemptCount { agent_id } => {
            // Explicit acquire actions / events only — not inferred from zero allocation.
            let n = result
                .resource_events
                .iter()
                .filter(|e| e.agent_id == agent_id && e.requested_quantity > 0)
                .count();
            Ok(ExtractedObservation::Numeric { value: n as f64 })
        }
        AllowedSimOutput::AnyAcquisitionAttempt => {
            let ok = result
                .resource_events
                .iter()
                .any(|e| e.requested_quantity > 0);
            Ok(ExtractedObservation::Boolean { value: ok })
        }
    }
}

pub fn reject_unknown_output_field(path: &str) -> Result<()> {
    Err(NullwakeError::Validation(format!(
        "unknown simulation output field '{path}' — allowlisted extractors only"
    )))
}
