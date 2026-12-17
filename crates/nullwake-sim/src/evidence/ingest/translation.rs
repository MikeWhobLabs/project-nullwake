//! Translation lineage — distinct from transcription and original artifact.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

use super::review::ReviewState;

pub const TRANSLATION_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranslationMethod {
    Human,
    PublishedDerivative,
    MachineGenerated,
    TransliterationOnly,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Translation {
    pub schema_version: String,
    pub translation_id: String,
    /// Source transcription ID (preferred) or original-language span locator.
    pub source_transcription_id: String,
    pub source_language: String,
    pub target_language: String,
    pub method: TranslationMethod,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translator_or_tool: Option<String>,
    pub translated_text: String,
    #[serde(default)]
    pub ambiguous_terminology: Vec<String>,
    #[serde(default)]
    pub untranslated_segments: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alternative_rendering: Option<String>,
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

impl Translation {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != TRANSLATION_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported translation schema '{}'",
                self.schema_version
            )));
        }
        if self.translation_id.trim().is_empty() || self.source_transcription_id.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "translation_id and source_transcription_id required".into(),
            ));
        }
        if self.source_language.trim().is_empty() || self.target_language.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "source_language and target_language required".into(),
            ));
        }
        if matches!(self.method, TranslationMethod::MachineGenerated)
            && matches!(self.review_status, ReviewState::Reviewed)
        {
            return Err(NullwakeError::Validation(
                "machine translation cannot be Reviewed without human review of original-language passage"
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
