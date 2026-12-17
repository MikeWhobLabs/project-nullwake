//! Canonical, float-free locked experimental definitions (M7C).
//!
//! Digest strategy (`canonical_btreemap_json_no_floats_sha256`):
//! All structured maps use `BTreeMap` and all parameter values avoid IEEE-754
//! floating-point representations (`CanonicalParamValue`), ensuring identical
//! canonical JSON byte digests across platforms.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::case_id::CaseId;
use crate::digest::{hash_json, is_valid_sha256_hex};
use crate::error::{ResearchError, Result};
use crate::lifecycle::{validate_transition, ExperimentLifecycleState, LifecycleTransitionRecord};
use crate::namespace::validate_safe_segment;

pub const LOCKED_EXPERIMENT_SCHEMA_VERSION: &str = "1.0.0";
pub const CANONICAL_NO_FLOAT_DIGEST_STRATEGY: &str = "canonical_btreemap_json_no_floats_sha256";

/// Deterministic, float-free parameter value for locked experimental definitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "value")]
pub enum CanonicalParamValue {
    Integer(i64),
    Unsigned(u64),
    Bool(bool),
    Text(String),
    List(Vec<CanonicalParamValue>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeasurementDefinitionRef {
    pub measurement_id: String,
    pub measurement_kind: String,
    pub description: String,
    #[serde(default)]
    pub parameters: BTreeMap<String, CanonicalParamValue>,
}

impl MeasurementDefinitionRef {
    pub fn validate(&self) -> Result<()> {
        if self.measurement_id.trim().is_empty()
            || self.measurement_kind.trim().is_empty()
            || self.description.trim().is_empty()
        {
            return Err(ResearchError::Validation(
                "measurement_id, measurement_kind, and description are required".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedComparisonSpec {
    pub comparison_id: String,
    pub left_witness_id: String,
    pub right_witness_id: String,
    pub normalization_profile_id: String,
    pub rationale: String,
}

impl PlannedComparisonSpec {
    pub fn validate(&self) -> Result<()> {
        if self.comparison_id.trim().is_empty()
            || self.left_witness_id.trim().is_empty()
            || self.right_witness_id.trim().is_empty()
            || self.normalization_profile_id.trim().is_empty()
            || self.rationale.trim().is_empty()
        {
            return Err(ResearchError::Validation(
                "planned comparison requires non-empty comparison_id, witnesses, profile_id, and rationale"
                    .into(),
            ));
        }
        Ok(())
    }
}

/// Complete, lockable experimental definition binding hypotheses, corpus digests,
/// witnesses, normalization profiles, measurements, parameters, and criteria.
/// Evaluation mode locked with the experiment specification so exploratory
/// runs cannot be retroactively reclassified as confirmatory held-out tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationMode {
    Exploratory,
    ConfirmatoryHeldOut,
    InfrastructureValidationFixture,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedExperimentDefinition {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub title: String,
    pub research_question: String,
    #[serde(default)]
    pub hypothesis_ids: Vec<String>,
    pub hypothesis_registry_digest: String,
    pub corpus_catalog_digest: String,
    #[serde(default)]
    pub source_ids: Vec<String>,
    #[serde(default)]
    pub witness_ids: Vec<String>,
    #[serde(default)]
    pub normalization_profile_ids: Vec<String>,
    #[serde(default)]
    pub normalization_profile_digests: BTreeMap<String, String>,
    #[serde(default)]
    pub measurement_definitions: Vec<MeasurementDefinitionRef>,
    #[serde(default)]
    pub parameters: BTreeMap<String, CanonicalParamValue>,
    #[serde(default)]
    pub inclusion_criteria: Vec<String>,
    #[serde(default)]
    pub exclusion_criteria: Vec<String>,
    #[serde(default)]
    pub planned_comparisons: Vec<PlannedComparisonSpec>,
    #[serde(default)]
    pub evaluation_criteria: Vec<String>,
    pub implementation_version: String,
    pub lifecycle_state: ExperimentLifecycleState,
    #[serde(default)]
    pub lifecycle_history: Vec<LifecycleTransitionRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revises: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition_manifest_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evaluation_mode: Option<EvaluationMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_seed: Option<u64>,
    pub digest_strategy: String,
    pub trust_limitation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock_digest: Option<String>,
}

impl LockedExperimentDefinition {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != LOCKED_EXPERIMENT_SCHEMA_VERSION {
            return Err(ResearchError::Validation(format!(
                "unsupported locked experiment schema_version '{}'; expected '{}'",
                self.schema_version, LOCKED_EXPERIMENT_SCHEMA_VERSION
            )));
        }
        validate_safe_segment("experiment_id", &self.experiment_id)?;
        if self.title.trim().is_empty()
            || self.research_question.trim().is_empty()
            || self.implementation_version.trim().is_empty()
            || self.trust_limitation.trim().is_empty()
        {
            return Err(ResearchError::Validation(format!(
                "experiment '{}' requires non-empty title, research_question, implementation_version, and trust_limitation",
                self.experiment_id
            )));
        }
        if self.digest_strategy != CANONICAL_NO_FLOAT_DIGEST_STRATEGY {
            return Err(ResearchError::Validation(format!(
                "experiment '{}' unsupported digest_strategy '{}'; expected '{}'",
                self.experiment_id, self.digest_strategy, CANONICAL_NO_FLOAT_DIGEST_STRATEGY
            )));
        }
        if !is_valid_sha256_hex(&self.hypothesis_registry_digest) {
            return Err(ResearchError::Validation(
                "hypothesis_registry_digest must be a 64-char lowercase SHA-256 hex digest".into(),
            ));
        }
        if !is_valid_sha256_hex(&self.corpus_catalog_digest) {
            return Err(ResearchError::Validation(
                "corpus_catalog_digest must be a 64-char lowercase SHA-256 hex digest".into(),
            ));
        }
        if self.hypothesis_ids.is_empty()
            || self.source_ids.is_empty()
            || self.witness_ids.is_empty()
            || self.normalization_profile_ids.is_empty()
            || self.measurement_definitions.is_empty()
            || self.inclusion_criteria.is_empty()
            || self.exclusion_criteria.is_empty()
            || self.evaluation_criteria.is_empty()
        {
            return Err(ResearchError::Validation(format!(
                "experiment '{}' requires non-empty hypotheses, sources, witnesses, profiles, measurements, inclusion/exclusion criteria, and evaluation_criteria",
                self.experiment_id
            )));
        }
        for pid in &self.normalization_profile_ids {
            let Some(d) = self.normalization_profile_digests.get(pid) else {
                return Err(ResearchError::Validation(format!(
                    "experiment '{}' missing normalization_profile_digests entry for '{}'",
                    self.experiment_id, pid
                )));
            };
            if !is_valid_sha256_hex(d) {
                return Err(ResearchError::Validation(format!(
                    "experiment '{}' normalization_profile_digests['{}'] is not a valid SHA-256 hex digest",
                    self.experiment_id, pid
                )));
            }
        }
        for m in &self.measurement_definitions {
            m.validate()?;
        }
        for c in &self.planned_comparisons {
            c.validate()?;
            if !self.witness_ids.contains(&c.left_witness_id)
                || !self.witness_ids.contains(&c.right_witness_id)
            {
                return Err(ResearchError::Validation(format!(
                    "planned comparison '{}' references witness outside experiment.witness_ids",
                    c.comparison_id
                )));
            }
            if !self
                .normalization_profile_ids
                .contains(&c.normalization_profile_id)
            {
                return Err(ResearchError::Validation(format!(
                    "planned comparison '{}' references profile '{}' outside experiment.normalization_profile_ids",
                    c.comparison_id, c.normalization_profile_id
                )));
            }
        }
        match (&self.partition_id, &self.partition_manifest_digest) {
            (Some(pid), Some(pd)) => {
                validate_safe_segment("partition_id", pid)?;
                if !is_valid_sha256_hex(pd) {
                    return Err(ResearchError::Validation(
                        "partition_manifest_digest must be a 64-char lowercase SHA-256 hex digest"
                            .into(),
                    ));
                }
            }
            (None, None) => {}
            _ => {
                return Err(ResearchError::Validation(
                    "partition_id and partition_manifest_digest must either both be set or both be omitted"
                        .into(),
                ));
            }
        }
        if self.evaluation_mode == Some(EvaluationMode::ConfirmatoryHeldOut)
            && self.partition_id.is_none()
        {
            return Err(ResearchError::Validation(
                "confirmatory_held_out evaluation_mode requires locked partition_id and partition_manifest_digest"
                    .into(),
            ));
        }
        if self.lifecycle_state.is_definition_immutable() && self.lock_digest.is_none() {
            return Err(ResearchError::LifecycleViolation(format!(
                "experiment '{}' in state {:?} must carry a lock_digest",
                self.experiment_id, self.lifecycle_state
            )));
        }
        if let Some(embedded) = &self.lock_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(ResearchError::IntegrityMismatch(format!(
                    "experiment '{}' lock_digest mismatch: embedded={}, computed={}",
                    self.experiment_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.lock_digest = None;
        hash_json(&copy)
    }

    pub fn verify_lock_digest(&self) -> Result<String> {
        let embedded = self.lock_digest.as_ref().ok_or_else(|| {
            ResearchError::LifecycleViolation(format!(
                "experiment '{}' is not locked (lock_digest unset)",
                self.experiment_id
            ))
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(ResearchError::IntegrityMismatch(format!(
                "experiment '{}' lock_digest mismatch: embedded={}, computed={}",
                self.experiment_id, embedded, computed
            )));
        }
        Ok(computed)
    }

    pub fn register(
        mut self,
        reason: impl Into<String>,
        actor: Option<String>,
        recorded_at_utc: Option<String>,
    ) -> Result<Self> {
        let reason = reason.into();
        if reason.trim().is_empty() {
            return Err(ResearchError::LifecycleViolation(
                "register transition requires a non-empty reason".into(),
            ));
        }
        validate_transition(self.lifecycle_state, ExperimentLifecycleState::Registered)?;
        let from = self.lifecycle_state;
        self.lifecycle_state = ExperimentLifecycleState::Registered;
        self.lifecycle_history.push(LifecycleTransitionRecord {
            from,
            to: ExperimentLifecycleState::Registered,
            reason,
            actor,
            recorded_at_utc,
        });
        self.lock_digest = None;
        self.validate()?;
        Ok(self)
    }

    pub fn lock(
        mut self,
        reason: impl Into<String>,
        actor: Option<String>,
        recorded_at_utc: Option<String>,
    ) -> Result<Self> {
        let reason = reason.into();
        if reason.trim().is_empty() {
            return Err(ResearchError::LifecycleViolation(
                "lock transition requires a non-empty reason".into(),
            ));
        }
        if self.lifecycle_state.is_definition_immutable() || self.lock_digest.is_some() {
            return Err(ResearchError::LifecycleViolation(format!(
                "experiment '{}' is already locked; create a revision instead of mutating",
                self.experiment_id
            )));
        }
        validate_transition(
            self.lifecycle_state,
            ExperimentLifecycleState::PredictionsLocked,
        )?;
        let from = self.lifecycle_state;
        self.lifecycle_state = ExperimentLifecycleState::PredictionsLocked;
        self.lifecycle_history.push(LifecycleTransitionRecord {
            from,
            to: ExperimentLifecycleState::PredictionsLocked,
            reason,
            actor,
            recorded_at_utc,
        });
        self.lock_digest = None;
        let digest = self.compute_digest()?;
        self.lock_digest = Some(digest);
        self.validate()?;
        Ok(self)
    }

    /// Create a revised `Draft` definition preserving the original locked spec untouched.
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
        revised.lock_digest = None;
        revised.validate()?;
        Ok(revised)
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

    /// Write a locked definition without silently overwriting an existing locked file.
    pub fn write_locked_no_overwrite(&self, path: &Path) -> Result<()> {
        self.validate()?;
        self.verify_lock_digest()?;
        if path.exists() {
            return Err(ResearchError::LifecycleViolation(format!(
                "refusing to overwrite existing locked experiment definition at '{}'",
                path.display()
            )));
        }
        self.write_json(path)
    }
}
