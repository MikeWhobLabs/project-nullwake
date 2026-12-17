//! Domain-neutral experiment result envelopes and outcome classifications.

use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::case_id::CaseId;
use crate::digest::hash_json;
use crate::error::{ResearchError, Result};
use crate::lifecycle::ExperimentLifecycleState;
use crate::reproducibility::{ExecutionEnvironmentInfo, ReproducibilityMetadata};

pub const RESULT_ENVELOPE_SCHEMA_VERSION: &str = "1.0.0";

/// Explicit outcome classification avoiding overstated causal claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeClassification {
    SupportedWithinTestedConstraints,
    ContradictedWithinTestedConstraints,
    Inconclusive,
    InvalidExperiment,
    InsufficientEvidence,
}

/// Domain-neutral result wrapper separating semantic findings from non-semantic runtime metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExperimentResultEnvelope<T = serde_json::Value> {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    #[serde(default)]
    pub hypothesis_ids: Vec<String>,
    pub lifecycle_state: ExperimentLifecycleState,
    pub reproducibility: ReproducibilityMetadata,
    pub payload: T,
    pub outcome_classification: OutcomeClassification,
    #[serde(default)]
    pub known_limitations: Vec<String>,
    pub epistemic_note: String,
    /// Non-semantic execution metadata (excluded from `semantic_digest`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<ExecutionEnvironmentInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semantic_digest: Option<String>,
}

impl<T: Serialize + Clone> ExperimentResultEnvelope<T> {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != RESULT_ENVELOPE_SCHEMA_VERSION {
            return Err(ResearchError::Validation(format!(
                "unsupported result envelope schema_version '{}'; expected '{}'",
                self.schema_version, RESULT_ENVELOPE_SCHEMA_VERSION
            )));
        }
        if self.case_id != self.reproducibility.case_id {
            return Err(ResearchError::Validation(format!(
                "envelope case_id '{}' does not match reproducibility.case_id '{}'",
                self.case_id, self.reproducibility.case_id
            )));
        }
        if self.experiment_id != self.reproducibility.experiment_id {
            return Err(ResearchError::Validation(format!(
                "envelope experiment_id '{}' does not match reproducibility.experiment_id '{}'",
                self.experiment_id, self.reproducibility.experiment_id
            )));
        }
        self.reproducibility.validate()?;
        if self.epistemic_note.trim().is_empty() {
            return Err(ResearchError::Validation(
                "epistemic_note cannot be empty".into(),
            ));
        }
        if let Some(embedded) = &self.semantic_digest {
            let computed = self.compute_semantic_digest()?;
            if embedded != &computed {
                return Err(ResearchError::IntegrityMismatch(format!(
                    "envelope '{}' semantic_digest mismatch: embedded={}, computed={}",
                    self.experiment_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    /// Compute canonical SHA-256 over semantic fields only (`environment` and `semantic_digest` stripped).
    pub fn compute_semantic_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.environment = None;
        copy.semantic_digest = None;
        hash_json(&copy)
    }

    pub fn with_semantic_digest(mut self) -> Result<Self> {
        self.semantic_digest = None;
        self.validate()?;
        self.semantic_digest = Some(self.compute_semantic_digest()?);
        Ok(self)
    }

    pub fn verify_semantic_digest(&self) -> Result<String> {
        let embedded = self.semantic_digest.as_ref().ok_or_else(|| {
            ResearchError::Validation(format!(
                "envelope '{}' semantic_digest is unset",
                self.experiment_id
            ))
        })?;
        let computed = self.compute_semantic_digest()?;
        if embedded != &computed {
            return Err(ResearchError::IntegrityMismatch(format!(
                "envelope '{}' semantic_digest mismatch: embedded={}, computed={}",
                self.experiment_id, embedded, computed
            )));
        }
        Ok(computed)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self)?;
        std::fs::write(path, bytes)?;
        Ok(())
    }
}

impl<T: DeserializeOwned + Serialize + Clone> ExperimentResultEnvelope<T> {
    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let env: Self = serde_json::from_slice(&bytes)?;
        env.validate()?;
        Ok(env)
    }
}
