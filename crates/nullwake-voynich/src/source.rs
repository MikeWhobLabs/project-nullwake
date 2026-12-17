//! Source artifact registration, licensing metadata, and raw-byte integrity checks.

use std::path::Path;

use nullwake_research::{hash_bytes, hash_json, is_valid_sha256_hex, validate_relative_path};
use serde::{Deserialize, Serialize};

use crate::error::{Result, VoynichError};
use crate::folio::FolioId;

pub const SOURCE_ARTIFACT_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    PrimaryManuscriptFacsimile,
    TranscriptionRepositoryFile,
    TranscriptionExcerpt,
    Documentation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseStatus {
    PublicDomain,
    Cc0PublicDomainDedication,
    Restricted,
    UnknownOrUnverified,
}

/// Authoritative provenance and integrity descriptor for a CASE-002 source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceArtifact {
    pub schema_version: String,
    pub source_id: String,
    pub title: String,
    pub kind: SourceKind,
    pub source_url: String,
    pub publisher_or_maintainer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrieval_date_utc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_or_revision: Option<String>,
    pub license_status: LicenseStatus,
    pub license_or_usage_conditions: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_relative_path: Option<String>,
    /// SHA-256 of the locally staged raw bytes (if staged locally).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_sha256: Option<String>,
    /// SHA-256 of the upstream full file from which a local excerpt was extracted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_full_file_sha256: Option<String>,
    #[serde(default)]
    pub excerpt_folio_scope: Vec<FolioId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcription_conventions: Option<String>,
    #[serde(default)]
    pub known_uncertainties: Vec<String>,
    #[serde(default)]
    pub provenance_limitations: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record_digest: Option<String>,
}

impl SourceArtifact {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SOURCE_ARTIFACT_SCHEMA_VERSION {
            return Err(VoynichError::Validation(format!(
                "source '{}' unsupported schema_version '{}'; expected '{}'",
                self.source_id, self.schema_version, SOURCE_ARTIFACT_SCHEMA_VERSION
            )));
        }
        if self.source_id.trim().is_empty()
            || self.title.trim().is_empty()
            || self.source_url.trim().is_empty()
            || self.publisher_or_maintainer.trim().is_empty()
            || self.license_or_usage_conditions.trim().is_empty()
        {
            return Err(VoynichError::Validation(format!(
                "source '{}' requires non-empty source_id, title, source_url, publisher_or_maintainer, and license_or_usage_conditions",
                self.source_id
            )));
        }
        if let Some(rel) = &self.local_relative_path {
            validate_relative_path("source.local_relative_path", rel)?;
            if self.content_sha256.is_none() {
                return Err(VoynichError::Validation(format!(
                    "source '{}' has local_relative_path without content_sha256",
                    self.source_id
                )));
            }
        }
        if let Some(h) = &self.content_sha256 {
            if !is_valid_sha256_hex(h) {
                return Err(VoynichError::Validation(format!(
                    "source '{}' content_sha256 must be 64 lowercase hex chars",
                    self.source_id
                )));
            }
        }
        if let Some(h) = &self.upstream_full_file_sha256 {
            if !is_valid_sha256_hex(h) {
                return Err(VoynichError::Validation(format!(
                    "source '{}' upstream_full_file_sha256 must be 64 lowercase hex chars",
                    self.source_id
                )));
            }
        }
        if matches!(self.kind, SourceKind::TranscriptionExcerpt)
            && self.excerpt_folio_scope.is_empty()
        {
            return Err(VoynichError::Validation(format!(
                "source '{}' is a TranscriptionExcerpt and must declare excerpt_folio_scope",
                self.source_id
            )));
        }
        if let Some(embedded) = &self.record_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(VoynichError::IntegrityMismatch(format!(
                    "source '{}' record_digest mismatch: embedded={}, computed={}",
                    self.source_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.record_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.record_digest = None;
        self.validate()?;
        self.record_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    /// Read and SHA-256 verify the local raw artifact bytes if staged on disk.
    pub fn verify_local_file(&self, case_root: &Path) -> Result<Option<String>> {
        self.validate()?;
        let Some(rel) = &self.local_relative_path else {
            return Ok(None);
        };
        let full_path = case_root.join(rel);
        let bytes = std::fs::read(&full_path).map_err(|e| {
            VoynichError::Validation(format!(
                "source '{}' missing local file '{}': {e}",
                self.source_id,
                full_path.display()
            ))
        })?;
        let actual = hash_bytes(&bytes);
        if let Some(expected) = &self.content_sha256 {
            if &actual != expected {
                return Err(VoynichError::IntegrityMismatch(format!(
                    "source '{}' raw file SHA-256 mismatch at '{}': expected={}, actual={}",
                    self.source_id,
                    full_path.display(),
                    expected,
                    actual
                )));
            }
        }
        Ok(Some(actual))
    }
}
