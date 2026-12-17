//! Standalone experiment reproducibility manifests separating deterministic
//! identities from volatile execution metadata.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::case_id::CaseId;
use crate::digest::{hash_json, is_valid_sha256_hex};
use crate::error::{ResearchError, Result};
use crate::namespace::validate_safe_segment;

pub const REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION: &str = "1.0.0";

/// Informational runtime metadata excluded from `deterministic_digest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolatileExecutionInfo {
    pub executed_at_utc: String,
    pub os: String,
    pub arch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_command: Option<String>,
}

impl VolatileExecutionInfo {
    pub fn validate(&self) -> Result<()> {
        if self.executed_at_utc.trim().is_empty()
            || self.os.trim().is_empty()
            || self.arch.trim().is_empty()
        {
            return Err(ResearchError::Validation(
                "volatile_metadata requires non-empty executed_at_utc, os, and arch".into(),
            ));
        }
        Ok(())
    }
}

/// Complete reproducibility manifest linking locked spec, inputs, outputs, and volatile context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperimentReproducibilityManifest {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub experiment_lock_digest: String,
    pub hypothesis_registry_digest: String,
    pub corpus_catalog_digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition_manifest_digest: Option<String>,
    pub input_source_digests: BTreeMap<String, String>,
    pub normalization_profile_digests: BTreeMap<String, String>,
    pub implementation_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_seed: Option<u64>,
    pub output_artifact_digests: BTreeMap<String, String>,
    #[serde(default)]
    pub known_limitations: Vec<String>,
    /// Volatile metadata kept separate from deterministic output hashes.
    pub volatile_metadata: VolatileExecutionInfo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deterministic_digest: Option<String>,
}

#[derive(Serialize)]
struct CanonicalManifestDigestView<'a> {
    schema_version: &'a str,
    case_id: &'a CaseId,
    experiment_id: &'a str,
    experiment_lock_digest: &'a str,
    hypothesis_registry_digest: &'a str,
    corpus_catalog_digest: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    partition_id: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    partition_manifest_digest: &'a Option<String>,
    input_source_digests: &'a BTreeMap<String, String>,
    normalization_profile_digests: &'a BTreeMap<String, String>,
    implementation_version: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    random_seed: &'a Option<u64>,
    output_artifact_digests: &'a BTreeMap<String, String>,
    known_limitations: &'a Vec<String>,
}

impl ExperimentReproducibilityManifest {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION {
            return Err(ResearchError::Validation(format!(
                "unsupported reproducibility manifest schema_version '{}'; expected '{}'",
                self.schema_version, REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION
            )));
        }
        validate_safe_segment("experiment_id", &self.experiment_id)?;
        for (label, digest) in [
            ("experiment_lock_digest", &self.experiment_lock_digest),
            (
                "hypothesis_registry_digest",
                &self.hypothesis_registry_digest,
            ),
            ("corpus_catalog_digest", &self.corpus_catalog_digest),
        ] {
            if !is_valid_sha256_hex(digest) {
                return Err(ResearchError::Validation(format!(
                    "{label} must be a 64-char lowercase SHA-256 hex digest"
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
        if self.input_source_digests.is_empty()
            || self.normalization_profile_digests.is_empty()
            || self.output_artifact_digests.is_empty()
        {
            return Err(ResearchError::Validation(
                "manifest requires non-empty input_source_digests, normalization_profile_digests, and output_artifact_digests"
                    .into(),
            ));
        }
        for (k, v) in self
            .input_source_digests
            .iter()
            .chain(self.normalization_profile_digests.iter())
            .chain(self.output_artifact_digests.iter())
        {
            if !is_valid_sha256_hex(v) {
                return Err(ResearchError::Validation(format!(
                    "manifest digest entry '{k}' must be a 64-char lowercase SHA-256 hex digest"
                )));
            }
        }
        if self.implementation_version.trim().is_empty() {
            return Err(ResearchError::Validation(
                "implementation_version cannot be empty".into(),
            ));
        }
        self.volatile_metadata.validate()?;

        if let Some(embedded) = &self.deterministic_digest {
            let computed = self.compute_deterministic_digest()?;
            if embedded != &computed {
                return Err(ResearchError::IntegrityMismatch(format!(
                    "reproducibility manifest '{}' deterministic_digest mismatch: embedded={}, computed={}",
                    self.experiment_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    /// Hash only deterministic experiment inputs, parameters, and outputs (never `volatile_metadata`).
    pub fn compute_deterministic_digest(&self) -> Result<String> {
        let view = CanonicalManifestDigestView {
            schema_version: &self.schema_version,
            case_id: &self.case_id,
            experiment_id: &self.experiment_id,
            experiment_lock_digest: &self.experiment_lock_digest,
            hypothesis_registry_digest: &self.hypothesis_registry_digest,
            corpus_catalog_digest: &self.corpus_catalog_digest,
            partition_id: &self.partition_id,
            partition_manifest_digest: &self.partition_manifest_digest,
            input_source_digests: &self.input_source_digests,
            normalization_profile_digests: &self.normalization_profile_digests,
            implementation_version: &self.implementation_version,
            random_seed: &self.random_seed,
            output_artifact_digests: &self.output_artifact_digests,
            known_limitations: &self.known_limitations,
        };
        hash_json(&view)
    }

    pub fn with_deterministic_digest(mut self) -> Result<Self> {
        self.deterministic_digest = None;
        self.validate()?;
        self.deterministic_digest = Some(self.compute_deterministic_digest()?);
        Ok(self)
    }

    pub fn verify_deterministic_digest(&self) -> Result<String> {
        let embedded = self.deterministic_digest.as_ref().ok_or_else(|| {
            ResearchError::Validation(format!(
                "manifest '{}' is missing deterministic_digest",
                self.experiment_id
            ))
        })?;
        let computed = self.compute_deterministic_digest()?;
        if embedded != &computed {
            return Err(ResearchError::IntegrityMismatch(format!(
                "manifest '{}' deterministic_digest mismatch: embedded={}, computed={}",
                self.experiment_id, embedded, computed
            )));
        }
        Ok(computed)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let manifest: Self = serde_json::from_slice(&bytes)?;
        manifest.validate()?;
        Ok(manifest)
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
