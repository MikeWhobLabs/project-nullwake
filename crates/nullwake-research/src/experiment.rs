//! Domain-neutral research experiment definitions with pre-registration locking.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::case_id::CaseId;
use crate::digest::{hash_json, is_valid_sha256_hex};
use crate::error::{ResearchError, Result};
use crate::lifecycle::{validate_transition, ExperimentLifecycleState, LifecycleTransitionRecord};
use crate::manifest::validate_relative_path;
use crate::namespace::validate_safe_segment;

pub const EXPERIMENT_SPEC_SCHEMA_VERSION: &str = "1.0.0";

/// Explicit provenance link to a case input artifact used by an experiment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputArtifactRef {
    pub input_id: String,
    pub source_id: String,
    pub relative_path: String,
    pub file_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_digest: Option<String>,
    pub role: String,
}

impl InputArtifactRef {
    pub fn validate(&self) -> Result<()> {
        if self.input_id.trim().is_empty()
            || self.source_id.trim().is_empty()
            || self.role.trim().is_empty()
        {
            return Err(ResearchError::Validation(
                "input_id, source_id, and role are required on InputArtifactRef".into(),
            ));
        }
        validate_relative_path("input_ref.relative_path", &self.relative_path)?;
        if !is_valid_sha256_hex(&self.file_sha256) {
            return Err(ResearchError::Validation(format!(
                "input_ref '{}' file_sha256 must be 64 lowercase hex chars",
                self.input_id
            )));
        }
        if let Some(d) = &self.canonical_digest {
            if !is_valid_sha256_hex(d) {
                return Err(ResearchError::Validation(format!(
                    "input_ref '{}' canonical_digest must be 64 lowercase hex chars",
                    self.input_id
                )));
            }
        }
        Ok(())
    }
}

/// Domain-neutral, versioned definition of a research experiment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResearchExperimentSpec {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub title: String,
    pub research_question: String,
    #[serde(default)]
    pub hypothesis_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hypothesis_catalog_digest: Option<String>,
    #[serde(default)]
    pub input_refs: Vec<InputArtifactRef>,
    #[serde(default)]
    pub parameters: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_id: Option<String>,
    pub lifecycle_state: ExperimentLifecycleState,
    #[serde(default)]
    pub lifecycle_history: Vec<LifecycleTransitionRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revises: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_reason: Option<String>,
    #[serde(default)]
    pub known_limitations: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec_digest: Option<String>,
}

impl ResearchExperimentSpec {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != EXPERIMENT_SPEC_SCHEMA_VERSION {
            return Err(ResearchError::Validation(format!(
                "unsupported experiment spec schema_version '{}'; expected '{}'",
                self.schema_version, EXPERIMENT_SPEC_SCHEMA_VERSION
            )));
        }
        validate_safe_segment("experiment_id", &self.experiment_id)?;
        if self.title.trim().is_empty() || self.research_question.trim().is_empty() {
            return Err(ResearchError::Validation(format!(
                "experiment '{}' requires non-empty title and research_question",
                self.experiment_id
            )));
        }
        if self.lifecycle_state.is_definition_immutable() && self.hypothesis_ids.is_empty() {
            return Err(ResearchError::LifecycleViolation(format!(
                "experiment '{}' cannot be in {:?} without at least one registered hypothesis_id",
                self.experiment_id, self.lifecycle_state
            )));
        }
        if let Some(d) = &self.hypothesis_catalog_digest {
            if !is_valid_sha256_hex(d) {
                return Err(ResearchError::Validation(
                    "hypothesis_catalog_digest must be 64 lowercase hex chars".into(),
                ));
            }
        }
        for iref in &self.input_refs {
            iref.validate()?;
        }
        if let Some(embedded) = &self.spec_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(ResearchError::IntegrityMismatch(format!(
                    "experiment '{}' spec_digest mismatch: embedded={}, computed={}",
                    self.experiment_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.spec_digest = None;
        hash_json(&copy)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.spec_digest = None;
        self.validate()?;
        self.spec_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn verify_embedded_digest(&self) -> Result<String> {
        let embedded = self.spec_digest.as_ref().ok_or_else(|| {
            ResearchError::Validation(format!(
                "experiment '{}' spec_digest is unset",
                self.experiment_id
            ))
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(ResearchError::IntegrityMismatch(format!(
                "experiment '{}' spec_digest mismatch: embedded={}, computed={}",
                self.experiment_id, embedded, computed
            )));
        }
        Ok(computed)
    }

    pub fn transition_to(
        mut self,
        next: ExperimentLifecycleState,
        reason: impl Into<String>,
        actor: Option<String>,
        recorded_at_utc: Option<String>,
    ) -> Result<Self> {
        let reason = reason.into();
        if reason.trim().is_empty() {
            return Err(ResearchError::LifecycleViolation(
                "lifecycle transition requires a non-empty reason".into(),
            ));
        }
        validate_transition(self.lifecycle_state, next)?;
        let from = self.lifecycle_state;
        if matches!(next, ExperimentLifecycleState::PredictionsLocked)
            && self.hypothesis_ids.is_empty()
        {
            return Err(ResearchError::LifecycleViolation(format!(
                "experiment '{}' requires at least one hypothesis_id before locking predictions",
                self.experiment_id
            )));
        }
        self.lifecycle_state = next;
        self.lifecycle_history.push(LifecycleTransitionRecord {
            from,
            to: next,
            reason,
            actor,
            recorded_at_utc,
        });
        self.with_digest()
    }

    pub fn lock_predictions(
        self,
        reason: impl Into<String>,
        actor: Option<String>,
        recorded_at_utc: Option<String>,
    ) -> Result<Self> {
        self.transition_to(
            ExperimentLifecycleState::PredictionsLocked,
            reason,
            actor,
            recorded_at_utc,
        )
    }

    /// Create a revised `Draft` experiment specification preserving the original unchanged.
    pub fn revise(
        &self,
        new_experiment_id: impl Into<String>,
        reason: impl Into<String>,
    ) -> Result<Self> {
        let new_id = new_experiment_id.into();
        let reason = reason.into();
        validate_safe_segment("new_experiment_id", &new_id)?;
        if new_id == self.experiment_id {
            return Err(ResearchError::LifecycleViolation(
                "revised experiment must use a distinct experiment_id".into(),
            ));
        }
        if reason.trim().is_empty() {
            return Err(ResearchError::Validation(
                "revision_reason cannot be empty".into(),
            ));
        }
        let mut revised = self.clone();
        revised.experiment_id = new_id;
        revised.lifecycle_state = ExperimentLifecycleState::Draft;
        revised.lifecycle_history = Vec::new();
        revised.revises = Some(self.experiment_id.clone());
        revised.revision_reason = Some(reason);
        revised.spec_digest = None;
        revised.with_digest()
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let spec: Self = serde_json::from_slice(&bytes)?;
        spec.validate()?;
        Ok(spec)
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
