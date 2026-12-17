//! Content-addressed immutable source artifacts.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_bytes;

pub const ARTIFACT_SCHEMA_VERSION: &str = "1.0.0";
/// Soft upper bound for untrusted historical artifacts (64 MiB).
pub const MAX_ARTIFACT_BYTES: usize = 64 * 1024 * 1024;

pub type ArtifactId = String;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceArtifact {
    pub schema_version: String,
    /// Content-addressed ID: `sha256:<hex>`.
    pub artifact_id: ArtifactId,
    pub sha256: String,
    pub byte_size: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_filename: Option<String>,
    /// Relative path under the artifact store root.
    pub storage_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl SourceArtifact {
    pub fn id_from_digest(sha256: &str) -> ArtifactId {
        format!("sha256:{sha256}")
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != ARTIFACT_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported artifact schema '{}'",
                self.schema_version
            )));
        }
        if self.sha256.len() != 64 || !self.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(NullwakeError::Validation(
                "artifact sha256 must be 64 hex chars".into(),
            ));
        }
        if self.artifact_id != Self::id_from_digest(&self.sha256) {
            return Err(NullwakeError::Validation(
                "artifact_id must equal sha256:<digest>".into(),
            ));
        }
        if self.byte_size == 0 {
            return Err(NullwakeError::Validation("empty artifact rejected".into()));
        }
        if self.byte_size > MAX_ARTIFACT_BYTES {
            return Err(NullwakeError::Validation(format!(
                "artifact exceeds MAX_ARTIFACT_BYTES ({MAX_ARTIFACT_BYTES})"
            )));
        }
        Ok(())
    }
}

/// On-disk content-addressed store. Original bytes are never rewritten in place.
#[derive(Debug, Clone)]
pub struct ArtifactStore {
    root: PathBuf,
    index: BTreeMap<ArtifactId, SourceArtifact>,
}

impl ArtifactStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        std::fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            index: BTreeMap::new(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn index(&self) -> &BTreeMap<ArtifactId, SourceArtifact> {
        &self.index
    }

    pub fn insert_index(&mut self, meta: SourceArtifact) -> Result<()> {
        meta.validate()?;
        self.index.insert(meta.artifact_id.clone(), meta);
        Ok(())
    }

    /// Store bytes immutably. Identical content returns the existing artifact.
    pub fn store_bytes(
        &mut self,
        bytes: &[u8],
        content_type: Option<String>,
        original_filename: Option<String>,
        notes: Option<String>,
    ) -> Result<SourceArtifact> {
        if bytes.is_empty() {
            return Err(NullwakeError::Validation("empty artifact rejected".into()));
        }
        if bytes.len() > MAX_ARTIFACT_BYTES {
            return Err(NullwakeError::Validation(format!(
                "artifact exceeds MAX_ARTIFACT_BYTES ({MAX_ARTIFACT_BYTES})"
            )));
        }
        // Path safety: reject absolute / traversal filenames for storage naming only.
        if let Some(name) = &original_filename {
            if name.contains("..")
                || name.contains('/')
                || name.contains('\\')
                || Path::new(name).is_absolute()
            {
                return Err(NullwakeError::Validation(
                    "unsafe original_filename rejected".into(),
                ));
            }
        }

        let sha = hash_bytes(bytes);
        let artifact_id = SourceArtifact::id_from_digest(&sha);
        if let Some(existing) = self.index.get(&artifact_id) {
            // Verify on-disk bytes still match — never silent overwrite.
            let path = self.root.join(&existing.storage_path);
            if path.exists() {
                let on_disk = std::fs::read(&path)?;
                if hash_bytes(&on_disk) != sha {
                    return Err(NullwakeError::Validation(format!(
                        "store corruption: indexed artifact {artifact_id} bytes mismatch"
                    )));
                }
            }
            return Ok(existing.clone());
        }

        let storage_path = format!("objects/{}/{sha}", &sha[..2]);
        let full = self.root.join(&storage_path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if full.exists() {
            let on_disk = std::fs::read(&full)?;
            if hash_bytes(&on_disk) != sha {
                return Err(NullwakeError::Validation(
                    "content-address collision with mismatched bytes".into(),
                ));
            }
        } else {
            std::fs::write(&full, bytes)?;
        }

        let meta = SourceArtifact {
            schema_version: ARTIFACT_SCHEMA_VERSION.into(),
            artifact_id: artifact_id.clone(),
            sha256: sha,
            byte_size: bytes.len(),
            content_type,
            original_filename,
            storage_path,
            notes,
        };
        meta.validate()?;
        self.index.insert(artifact_id, meta.clone());
        Ok(meta)
    }

    pub fn verify_digest(&self, artifact_id: &str) -> Result<bool> {
        let meta = self.index.get(artifact_id).ok_or_else(|| {
            NullwakeError::Validation(format!("unknown artifact '{artifact_id}'"))
        })?;
        let path = self.root.join(&meta.storage_path);
        let bytes = std::fs::read(&path)?;
        Ok(hash_bytes(&bytes) == meta.sha256 && bytes.len() == meta.byte_size)
    }

    pub fn read_bytes(&self, artifact_id: &str) -> Result<Vec<u8>> {
        let meta = self.index.get(artifact_id).ok_or_else(|| {
            NullwakeError::Validation(format!("unknown artifact '{artifact_id}'"))
        })?;
        Ok(std::fs::read(self.root.join(&meta.storage_path))?)
    }
}
