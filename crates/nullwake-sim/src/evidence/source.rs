//! Versioned source identity for the evidence catalog.
//!
//! Source categories describe origin and nature of information.
//! They must not automatically determine credibility.
//!
//! A later summary repeating an earlier report is not an independent confirmation.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

use super::unknown::FieldPresence;

pub const SOURCE_SCHEMA_VERSION: &str = "1.0.0";

pub type SourceId = String;

/// Origin / nature of a source. Not a credibility score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceCategory {
    PhysicalObservationRecord,
    ContemporaneousDocument,
    WitnessAccount,
    LaterRecollection,
    MeasurementRecord,
    Photograph,
    DerivedAnalysis,
    SecondarySummary,
    SyntheticFixture,
}

/// Accessibility / availability of the source material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessibilityStatus {
    Available,
    PartiallyAvailable,
    Unavailable,
    Restricted,
    SyntheticOnly,
}

/// Versioned source record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceRecord {
    pub schema_version: String,
    pub source_id: SourceId,
    pub category: SourceCategory,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub originator: Option<String>,
    /// Creation date or interval as documentary string (not forced to a clock).
    #[serde(default)]
    pub creation: FieldPresence<String>,
    #[serde(default)]
    pub acquisition_date: FieldPresence<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_locator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_language: Option<String>,
    /// Content digest where the original bytes/text are verifiable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_digest: Option<String>,
    /// Parent or derivative source references (dependencies).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parent_sources: Vec<SourceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance_notes: Option<String>,
    pub accessibility: AccessibilityStatus,
    /// Digest of this source record (cleared before hashing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record_digest: Option<String>,
}

impl SourceRecord {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SOURCE_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "source '{}': unsupported schema_version '{}'; expected '{}'",
                self.source_id, self.schema_version, SOURCE_SCHEMA_VERSION
            )));
        }
        if self.source_id.trim().is_empty() {
            return Err(NullwakeError::Validation("empty source_id".into()));
        }
        if self.title.trim().is_empty() {
            return Err(NullwakeError::Validation(format!(
                "source '{}': empty title",
                self.source_id
            )));
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut stripped = self.clone();
        stripped.record_digest = None;
        hash_json(&stripped)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.validate()?;
        self.record_digest = Some(self.compute_digest()?);
        Ok(self)
    }
}
