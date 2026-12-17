//! Evidence records — what was documented, observed, or reported.
//!
//! An evidence record must not manufacture precision absent from its source.
//! Distinguishes observed / reported / measured / inferred / assumed.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

use super::epistemic::EpistemicClass;
use super::source::SourceId;
use super::space::LocationQualifier;
use super::time::TemporalQualifier;
use super::unknown::FieldPresence;

pub const EVIDENCE_SCHEMA_VERSION: &str = "1.0.0";

pub type EvidenceId = String;

/// How the evidence record relates to a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceRef {
    Source(SourceId),
    SourceUnknown { notes: Option<String> },
}

/// Kind of evidence record content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceRecordType {
    Observation,
    Report,
    Measurement,
    Interpretation,
    DerivedCalculation,
    Hypothesis,
    NegativeFinding,
    DocumentaryGap,
    Correction,
    Photograph,
    Other,
}

/// Recorded content — preserves structure without inventing precision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum EvidenceContent {
    Text {
        body: String,
    },
    Structured {
        /// Deterministic key-value pairs (sorted on insert by catalog).
        fields: Vec<(String, String)>,
    },
    Measurement {
        quantity: String,
        value: f64,
        units: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uncertainty_absolute: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uncertainty_relative: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conditions: Option<String>,
    },
    Empty {
        reason: FieldPresence<()>,
    },
}

/// Versioned evidence record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidenceRecord {
    pub schema_version: String,
    pub evidence_id: EvidenceId,
    pub source: SourceRef,
    pub record_type: EvidenceRecordType,
    pub epistemic_class: EpistemicClass,
    pub content: EvidenceContent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_wording: Option<String>,
    #[serde(default)]
    pub event_time: FieldPresence<TemporalQualifier>,
    #[serde(default)]
    pub observation_time: FieldPresence<TemporalQualifier>,
    #[serde(default)]
    pub recording_time: FieldPresence<TemporalQualifier>,
    #[serde(default)]
    pub location: FieldPresence<LocationQualifier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection_method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncertainty_notes: Option<String>,
    /// Explicit list of fields that are unknown / not recorded on this record.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unknown_fields: Vec<String>,
    /// Prior revision this record corrects (append-only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corrects: Option<EvidenceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl EvidenceRecord {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != EVIDENCE_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "evidence '{}': unsupported schema_version '{}'; expected '{}'",
                self.evidence_id, self.schema_version, EVIDENCE_SCHEMA_VERSION
            )));
        }
        if self.evidence_id.trim().is_empty() {
            return Err(NullwakeError::Validation("empty evidence_id".into()));
        }
        if matches!(self.record_type, EvidenceRecordType::NegativeFinding) {
            match &self.content {
                EvidenceContent::Empty {
                    reason: FieldPresence::NegativeObservation { .. },
                } => {}
                EvidenceContent::Text { body } if !body.trim().is_empty() => {
                    if self.collection_method.as_ref().map(|s| s.trim().is_empty()) != Some(false)
                        && self.uncertainty_notes.is_none()
                    {
                        return Err(NullwakeError::Validation(format!(
                            "evidence '{}': negative finding requires observational context \
                             (collection_method or NegativeObservation content)",
                            self.evidence_id
                        )));
                    }
                }
                _ => {
                    return Err(NullwakeError::Validation(format!(
                        "evidence '{}': negative finding requires NegativeObservation content \
                         or textual finding with collection_method",
                        self.evidence_id
                    )));
                }
            }
        }
        validate_temporal_field(&self.event_time, "event_time", &self.evidence_id)?;
        validate_temporal_field(
            &self.observation_time,
            "observation_time",
            &self.evidence_id,
        )?;
        validate_temporal_field(&self.recording_time, "recording_time", &self.evidence_id)?;
        if let Some(loc) = self.location.as_known() {
            loc.validate()?;
        }
        match &self.content {
            EvidenceContent::Measurement {
                units,
                uncertainty_absolute,
                ..
            } => {
                if units.trim().is_empty() {
                    return Err(NullwakeError::Validation(format!(
                        "evidence '{}': measurement units must be non-empty",
                        self.evidence_id
                    )));
                }
                if let Some(u) = uncertainty_absolute {
                    if !u.is_finite() || *u < 0.0 {
                        return Err(NullwakeError::Validation(format!(
                            "evidence '{}': invalid measurement uncertainty",
                            self.evidence_id
                        )));
                    }
                }
            }
            EvidenceContent::Text { body } if body.is_empty() => {
                return Err(NullwakeError::Validation(format!(
                    "evidence '{}': empty text content",
                    self.evidence_id
                )));
            }
            _ => {}
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut stripped = self.clone();
        stripped.digest = None;
        hash_json(&stripped)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.validate()?;
        self.digest = Some(self.compute_digest()?);
        Ok(self)
    }
}

fn validate_temporal_field(
    field: &FieldPresence<TemporalQualifier>,
    name: &str,
    id: &str,
) -> Result<()> {
    if let Some(t) = field.as_known() {
        t.validate()
            .map_err(|e| NullwakeError::Validation(format!("evidence '{id}' {name}: {e}")))?;
    }
    Ok(())
}
