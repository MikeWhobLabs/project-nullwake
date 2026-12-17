//! Source acquisition metadata — retrieval context, not document creation time.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

use super::artifact::{ArtifactStore, SourceArtifact};

pub const ACQUISITION_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKindHint {
    Scan,
    Transcript,
    Translation,
    Derivative,
    Photograph,
    UnknownReproduction,
    SyntheticFixture,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcquisitionRecord {
    pub schema_version: String,
    pub acquisition_id: String,
    /// Content-addressed artifact produced (or shared) by this acquisition.
    pub artifact_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_url: Option<String>,
    #[serde(default)]
    pub redirect_chain: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_length: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acquired_filename: Option<String>,
    /// UTC retrieval timestamp (ISO-8601). Not the document creation time.
    pub retrieval_timestamp_utc: String,
    pub retrieval_method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_or_custodian: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_collection_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_original_creator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_creation_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publication_or_reproduction_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rights_or_license: Option<String>,
    pub artifact_kind_hint: ArtifactKindHint,
    #[serde(default)]
    pub retrieval_notes: Vec<String>,
    #[serde(default)]
    pub parent_source_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl AcquisitionRecord {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != ACQUISITION_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported acquisition schema '{}'",
                self.schema_version
            )));
        }
        if self.acquisition_id.trim().is_empty() || self.artifact_id.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "acquisition_id and artifact_id required".into(),
            ));
        }
        if self.retrieval_timestamp_utc.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "retrieval_timestamp_utc required (not document creation time)".into(),
            ));
        }
        if self.retrieval_method.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "retrieval_method required".into(),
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
pub struct AcquisitionFailure {
    pub acquisition_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_url: Option<String>,
    pub failure_reason: String,
    pub retrieval_timestamp_utc: String,
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Import local bytes into the artifact store and register an acquisition record.
/// Does not invent URLs. Network fetch is out-of-band; caller supplies retrieval metadata.
pub fn import_local_bytes(
    store: &mut ArtifactStore,
    bytes: &[u8],
    mut acquisition: AcquisitionRecord,
    content_type: Option<String>,
    filename: Option<String>,
) -> Result<(SourceArtifact, AcquisitionRecord)> {
    let artifact = store.store_bytes(
        bytes,
        content_type
            .clone()
            .or_else(|| acquisition.content_type.clone()),
        filename
            .clone()
            .or_else(|| acquisition.acquired_filename.clone()),
        None,
    )?;
    acquisition.artifact_id = artifact.artifact_id.clone();
    if acquisition.content_type.is_none() {
        acquisition.content_type = artifact.content_type.clone();
    }
    if acquisition.content_length.is_none() {
        acquisition.content_length = Some(artifact.byte_size as u64);
    }
    if acquisition.acquired_filename.is_none() {
        acquisition.acquired_filename = artifact.original_filename.clone();
    }
    if acquisition.retrieval_method.trim().is_empty() {
        acquisition.retrieval_method = "local_import".into();
    }
    let acquisition = acquisition.with_digest()?;
    Ok((artifact, acquisition))
}
