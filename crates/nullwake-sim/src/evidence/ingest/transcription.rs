//! Versioned transcription lineage — distinct from original artifact and translation.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

use super::review::ReviewState;

pub const TRANSCRIPTION_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptionMethod {
    Manual,
    ExistingArchivalTranscription,
    OcrAssisted,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transcription {
    pub schema_version: String,
    pub transcription_id: String,
    pub artifact_id: String,
    pub locator_id: String,
    pub original_language: String,
    pub method: TranscriptionMethod,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_and_version: Option<String>,
    pub transcribed_text: String,
    #[serde(default)]
    pub uncertain_or_illegible_spans: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editor_or_proposer: Option<String>,
    pub review_status: ReviewState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revises: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl Transcription {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != TRANSCRIPTION_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported transcription schema '{}'",
                self.schema_version
            )));
        }
        if self.transcription_id.trim().is_empty()
            || self.artifact_id.trim().is_empty()
            || self.locator_id.trim().is_empty()
        {
            return Err(NullwakeError::Validation(
                "transcription_id, artifact_id, locator_id required".into(),
            ));
        }
        if self.original_language.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "original_language required".into(),
            ));
        }
        if matches!(self.method, TranscriptionMethod::OcrAssisted)
            && matches!(self.review_status, ReviewState::Reviewed)
        {
            return Err(NullwakeError::Validation(
                "OCR transcription cannot be Reviewed without visible-source comparison (use reviewed_with_limitations or pending)"
                    .into(),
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

/// Create a corrected transcription; original is retained by the caller.
pub fn correct_transcription(
    original: &Transcription,
    new_id: impl Into<String>,
    new_text: impl Into<String>,
    reason: impl Into<String>,
    editor: Option<String>,
) -> Result<Transcription> {
    revise_transcription(
        original,
        new_id,
        Some(new_text.into()),
        None,
        reason,
        editor,
    )
}

/// Version a transcription, optionally retargeting locator and/or text.
/// Original identity is preserved by the caller; this record `revises` it.
pub fn revise_transcription(
    original: &Transcription,
    new_id: impl Into<String>,
    new_text: Option<String>,
    new_locator_id: Option<String>,
    reason: impl Into<String>,
    editor: Option<String>,
) -> Result<Transcription> {
    Transcription {
        schema_version: TRANSCRIPTION_SCHEMA_VERSION.into(),
        transcription_id: new_id.into(),
        artifact_id: original.artifact_id.clone(),
        locator_id: new_locator_id.unwrap_or_else(|| original.locator_id.clone()),
        original_language: original.original_language.clone(),
        method: original.method,
        tool_and_version: original.tool_and_version.clone(),
        transcribed_text: new_text.unwrap_or_else(|| original.transcribed_text.clone()),
        uncertain_or_illegible_spans: original.uncertain_or_illegible_spans.clone(),
        editor_or_proposer: editor,
        review_status: ReviewState::TranscriptionPendingReview,
        revises: Some(original.transcription_id.clone()),
        revision_reason: Some(reason.into()),
        notes: Some(
            "revision preserves original transcription identity; may retarget supporting locator"
                .into(),
        ),
        digest: None,
    }
    .with_digest()
}
