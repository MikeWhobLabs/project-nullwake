//! Versioned archival raster artifact catalog with optional on-disk SHA-256 verification.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use nullwake_research::{hash_json, is_valid_sha256_hex, validate_relative_path};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Result, VisionError};

pub const VISION_CATALOG_SCHEMA_VERSION: &str = "1.0.0";

/// Single raw archival image entry in a `VisionCatalog`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisionArtifactRecord {
    pub artifact_id: String,
    pub filename: String,
    pub series: String,
    pub brightness_step: u32,
    pub relative_path: String,
    pub source_url: String,
    pub bytes: u64,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    pub bits_per_sample: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dpi_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dpi_y: Option<f64>,
    pub photometric_interpretation: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub make: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub software: Option<String>,
}

/// Immutable provenance catalog describing raw archival scans for an optical investigation case.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisionCatalog {
    pub schema_version: String,
    pub case_id: String,
    pub source_page: String,
    pub attribution: String,
    pub copyright_note: String,
    pub retrieved_utc: String,
    pub artifacts: Vec<VisionArtifactRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_digest: Option<String>,
}

impl VisionCatalog {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != VISION_CATALOG_SCHEMA_VERSION {
            return Err(VisionError::Catalog(format!(
                "unsupported vision catalog schema_version '{}'; expected '{}'",
                self.schema_version, VISION_CATALOG_SCHEMA_VERSION
            )));
        }
        if self.case_id.trim().is_empty() || self.source_page.trim().is_empty() {
            return Err(VisionError::Catalog(
                "vision catalog requires non-empty case_id and source_page".into(),
            ));
        }
        if self.artifacts.is_empty() {
            return Err(VisionError::Catalog(
                "vision catalog must list at least one artifact".into(),
            ));
        }
        let mut seen = BTreeSet::new();
        for art in &self.artifacts {
            if !seen.insert(&art.artifact_id) {
                return Err(VisionError::Catalog(format!(
                    "duplicate artifact_id '{}'",
                    art.artifact_id
                )));
            }
            validate_relative_path("artifact.relative_path", &art.relative_path)?;
            if !is_valid_sha256_hex(&art.sha256) {
                return Err(VisionError::Catalog(format!(
                    "artifact '{}' has invalid SHA-256 hex digest",
                    art.artifact_id
                )));
            }
            if art.width == 0 || art.height == 0 {
                return Err(VisionError::Catalog(format!(
                    "artifact '{}' has invalid dimensions {}x{}",
                    art.artifact_id, art.width, art.height
                )));
            }
        }
        if let Some(embedded) = &self.catalog_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(VisionError::Catalog(format!(
                    "catalog_digest mismatch: embedded={embedded}, computed={computed}"
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.catalog_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.catalog_digest = None;
        self.validate()?;
        self.catalog_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn verify_embedded_digest(&self) -> Result<String> {
        let embedded = self
            .catalog_digest
            .as_ref()
            .ok_or_else(|| VisionError::Catalog("catalog_digest is unset".into()))?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(VisionError::Catalog(format!(
                "catalog_digest mismatch: embedded={embedded}, computed={computed}"
            )));
        }
        Ok(computed)
    }

    /// Verify every cataloged file exists on disk under `case_dir` and matches byte length + SHA-256.
    pub fn verify_local_files(&self, case_dir: &Path) -> Result<usize> {
        self.validate()?;
        let mut buf = vec![0u8; 1 << 20];
        let mut verified = 0usize;
        for art in &self.artifacts {
            let full = case_dir.join(&art.relative_path);
            if !full.is_file() {
                return Err(VisionError::Catalog(format!(
                    "missing local artifact file for '{}': {}",
                    art.artifact_id,
                    full.display()
                )));
            }
            let meta_len = fs::metadata(&full)?.len();
            if meta_len != art.bytes {
                return Err(VisionError::Catalog(format!(
                    "byte size mismatch for '{}': expected {}, found {meta_len}",
                    art.artifact_id, art.bytes
                )));
            }
            let mut file = File::open(&full)?;
            let mut hasher = Sha256::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            let actual = hex::encode(hasher.finalize());
            if actual != art.sha256 {
                return Err(VisionError::Catalog(format!(
                    "SHA-256 mismatch for '{}': expected {}, found {actual}",
                    art.artifact_id, art.sha256
                )));
            }
            verified += 1;
        }
        Ok(verified)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        let cat: Self = serde_json::from_slice(&bytes)?;
        cat.validate()?;
        Ok(cat)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self)?;
        fs::write(path, bytes)?;
        Ok(())
    }
}
