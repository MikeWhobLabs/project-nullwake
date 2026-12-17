//! Domain-neutral hypothesis registration and immutable digest verification (M7C).
//!
//! Supports competing hypothesis families with explicit assumptions, falsifiers,
//! limitations, and `not_yet_specified` predictions (never fabricating numeric
//! predictions simply to populate fields).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::case_id::CaseId;
use crate::digest::hash_json;
use crate::error::{ResearchError, Result};
use crate::namespace::validate_safe_segment;

pub const REGISTERED_HYPOTHESIS_SCHEMA_VERSION: &str = "1.0.0";
pub const HYPOTHESIS_REGISTRY_SCHEMA_VERSION: &str = "1.0.0";

/// Explicit measurable prediction declaration allowing `not_yet_specified`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status")]
pub enum PredictionSpec {
    NotYetSpecified {
        reason: String,
    },
    Specified {
        prediction_id: String,
        target_measurement: String,
        expectation: String,
        #[serde(default)]
        conditions: Vec<String>,
    },
}

impl PredictionSpec {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::NotYetSpecified { reason } => {
                if reason.trim().is_empty() {
                    return Err(ResearchError::Validation(
                        "not_yet_specified prediction requires a non-empty reason".into(),
                    ));
                }
            }
            Self::Specified {
                prediction_id,
                target_measurement,
                expectation,
                ..
            } => {
                if prediction_id.trim().is_empty()
                    || target_measurement.trim().is_empty()
                    || expectation.trim().is_empty()
                {
                    return Err(ResearchError::Validation(
                        "specified prediction requires prediction_id, target_measurement, and expectation"
                            .into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Registered competing hypothesis or hypothesis family.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisteredHypothesis {
    pub schema_version: String,
    pub hypothesis_id: String,
    pub case_id: CaseId,
    pub title: String,
    pub description: String,
    pub mechanism_family: String,
    #[serde(default)]
    pub assumptions: Vec<String>,
    #[serde(default)]
    pub measurable_predictions: Vec<PredictionSpec>,
    #[serde(default)]
    pub potential_falsifiers: Vec<String>,
    #[serde(default)]
    pub required_evidence: Vec<String>,
    #[serde(default)]
    pub known_limitations: Vec<String>,
    pub registration_version: String,
    pub registered_at_utc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revises: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_digest: Option<String>,
}

impl RegisteredHypothesis {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != REGISTERED_HYPOTHESIS_SCHEMA_VERSION {
            return Err(ResearchError::Validation(format!(
                "unsupported hypothesis schema_version '{}'; expected '{}'",
                self.schema_version, REGISTERED_HYPOTHESIS_SCHEMA_VERSION
            )));
        }
        validate_safe_segment("hypothesis_id", &self.hypothesis_id)?;
        if self.title.trim().is_empty()
            || self.description.trim().is_empty()
            || self.mechanism_family.trim().is_empty()
            || self.registration_version.trim().is_empty()
            || self.registered_at_utc.trim().is_empty()
        {
            return Err(ResearchError::Validation(format!(
                "hypothesis '{}' requires non-empty title, description, mechanism_family, registration_version, and registered_at_utc",
                self.hypothesis_id
            )));
        }
        if self.assumptions.is_empty()
            || self.measurable_predictions.is_empty()
            || self.potential_falsifiers.is_empty()
            || self.required_evidence.is_empty()
            || self.known_limitations.is_empty()
        {
            return Err(ResearchError::Validation(format!(
                "hypothesis '{}' requires non-empty assumptions, measurable_predictions, potential_falsifiers, required_evidence, and known_limitations",
                self.hypothesis_id
            )));
        }
        for pred in &self.measurable_predictions {
            pred.validate()?;
        }
        if let Some(embedded) = &self.content_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(ResearchError::IntegrityMismatch(format!(
                    "hypothesis '{}' content_digest mismatch: embedded={}, computed={}",
                    self.hypothesis_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.content_digest = None;
        hash_json(&copy)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.content_digest = None;
        self.validate()?;
        self.content_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn verify_embedded_digest(&self) -> Result<String> {
        let embedded = self.content_digest.as_ref().ok_or_else(|| {
            ResearchError::Validation(format!(
                "hypothesis '{}' content_digest is unset",
                self.hypothesis_id
            ))
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(ResearchError::IntegrityMismatch(format!(
                "hypothesis '{}' content_digest mismatch: embedded={}, computed={}",
                self.hypothesis_id, embedded, computed
            )));
        }
        Ok(computed)
    }
}

/// Deterministic, content-addressed registry of competing hypotheses for a case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HypothesisRegistry {
    pub schema_version: String,
    pub case_id: CaseId,
    pub registry_id: String,
    pub title: String,
    #[serde(default)]
    pub hypotheses: BTreeMap<String, RegisteredHypothesis>,
    pub epistemic_note: String,
    pub trust_limitation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry_digest: Option<String>,
}

impl HypothesisRegistry {
    pub fn new(
        case_id: CaseId,
        registry_id: impl Into<String>,
        title: impl Into<String>,
        epistemic_note: impl Into<String>,
        trust_limitation: impl Into<String>,
    ) -> Self {
        Self {
            schema_version: HYPOTHESIS_REGISTRY_SCHEMA_VERSION.into(),
            case_id,
            registry_id: registry_id.into(),
            title: title.into(),
            hypotheses: BTreeMap::new(),
            epistemic_note: epistemic_note.into(),
            trust_limitation: trust_limitation.into(),
            registry_digest: None,
        }
    }

    pub fn register(&mut self, hypothesis: RegisteredHypothesis) -> Result<()> {
        let h = hypothesis.with_digest()?;
        if h.case_id != self.case_id {
            return Err(ResearchError::Validation(format!(
                "hypothesis '{}' case_id '{}' does not match registry case_id '{}'",
                h.hypothesis_id, h.case_id, self.case_id
            )));
        }
        if self.hypotheses.contains_key(&h.hypothesis_id) {
            return Err(ResearchError::Registry(format!(
                "duplicate hypothesis_id '{}'",
                h.hypothesis_id
            )));
        }
        self.hypotheses.insert(h.hypothesis_id.clone(), h);
        self.registry_digest = None;
        Ok(())
    }

    pub fn get(&self, hypothesis_id: &str) -> Option<&RegisteredHypothesis> {
        self.hypotheses.get(hypothesis_id)
    }

    pub fn list(&self) -> Vec<&RegisteredHypothesis> {
        self.hypotheses.values().collect()
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != HYPOTHESIS_REGISTRY_SCHEMA_VERSION {
            return Err(ResearchError::Validation(format!(
                "unsupported hypothesis registry schema_version '{}'; expected '{}'",
                self.schema_version, HYPOTHESIS_REGISTRY_SCHEMA_VERSION
            )));
        }
        if self.registry_id.trim().is_empty()
            || self.title.trim().is_empty()
            || self.epistemic_note.trim().is_empty()
            || self.trust_limitation.trim().is_empty()
        {
            return Err(ResearchError::Validation(
                "registry_id, title, epistemic_note, and trust_limitation are required".into(),
            ));
        }
        if self.hypotheses.is_empty() {
            return Err(ResearchError::Validation(
                "hypothesis registry must contain at least one registered hypothesis".into(),
            ));
        }
        for (k, h) in &self.hypotheses {
            if k != &h.hypothesis_id {
                return Err(ResearchError::Validation(format!(
                    "hypothesis map key '{}' != hypothesis_id '{}'",
                    k, h.hypothesis_id
                )));
            }
            if h.case_id != self.case_id {
                return Err(ResearchError::Validation(format!(
                    "hypothesis '{}' case_id '{}' != registry case_id '{}'",
                    h.hypothesis_id, h.case_id, self.case_id
                )));
            }
            h.validate()?;
        }
        if let Some(embedded) = &self.registry_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(ResearchError::IntegrityMismatch(format!(
                    "hypothesis registry '{}' digest mismatch: embedded={}, computed={}",
                    self.registry_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.registry_digest = None;
        hash_json(&copy)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.registry_digest = None;
        self.validate()?;
        self.registry_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn verify_embedded_digest(&self) -> Result<String> {
        let embedded = self.registry_digest.as_ref().ok_or_else(|| {
            ResearchError::Validation(format!(
                "hypothesis registry '{}' registry_digest is unset",
                self.registry_id
            ))
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(ResearchError::IntegrityMismatch(format!(
                "hypothesis registry '{}' digest mismatch: embedded={}, computed={}",
                self.registry_id, embedded, computed
            )));
        }
        Ok(computed)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let reg: Self = serde_json::from_slice(&bytes)?;
        reg.validate()?;
        Ok(reg)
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
