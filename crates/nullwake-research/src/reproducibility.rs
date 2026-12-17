//! Reproducibility metadata and non-semantic execution environment descriptors.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::case_id::CaseId;
use crate::digest::is_valid_sha256_hex;
use crate::error::{ResearchError, Result};

pub const REPRODUCIBILITY_SCHEMA_VERSION: &str = "1.0.0";

pub const DEFAULT_INTEGRITY_NOTE: &str =
    "Digests establish content and parameter integrity against recorded inputs only. \
     They do not establish historical authenticity, causation, or external reviewer identity.";

/// Non-semantic execution context excluded from semantic result digests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionEnvironmentInfo {
    pub os: String,
    pub arch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_clock_utc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_label: Option<String>,
}

impl ExecutionEnvironmentInfo {
    pub fn current() -> Self {
        Self {
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            wall_clock_utc: None,
            host_label: None,
        }
    }
}

/// Deterministic provenance & versioning block carried by every research result envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReproducibilityMetadata {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub spec_digest: String,
    #[serde(default)]
    pub input_digests: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    pub implementation_name: String,
    pub implementation_version: String,
    pub algorithm_version: String,
    pub integrity_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
}

impl ReproducibilityMetadata {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != REPRODUCIBILITY_SCHEMA_VERSION {
            return Err(ResearchError::Validation(format!(
                "unsupported reproducibility schema_version '{}'; expected '{}'",
                self.schema_version, REPRODUCIBILITY_SCHEMA_VERSION
            )));
        }
        if self.experiment_id.trim().is_empty()
            || self.implementation_name.trim().is_empty()
            || self.implementation_version.trim().is_empty()
            || self.algorithm_version.trim().is_empty()
        {
            return Err(ResearchError::Validation(
                "experiment_id, implementation_name, implementation_version, and algorithm_version are required"
                    .into(),
            ));
        }
        if !is_valid_sha256_hex(&self.spec_digest) {
            return Err(ResearchError::Validation(
                "spec_digest must be a 64-character lowercase SHA-256 hex digest".into(),
            ));
        }
        for (k, d) in &self.input_digests {
            if !is_valid_sha256_hex(d) {
                return Err(ResearchError::Validation(format!(
                    "input_digests['{k}'] must be a 64-character lowercase SHA-256 hex digest"
                )));
            }
        }
        if self.integrity_note.trim().is_empty() {
            return Err(ResearchError::Validation(
                "integrity_note cannot be empty".into(),
            ));
        }
        Ok(())
    }
}
