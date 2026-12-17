//! Case manifests and deterministic multi-case registry.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::case_id::{CaseDomain, CaseId, CaseStatus};
use crate::digest::{hash_json, is_valid_sha256_hex};
use crate::error::{ResearchError, Result};
use crate::namespace::CaseNamespace;

pub const CASE_MANIFEST_SCHEMA_VERSION: &str = "1.0.0";

/// Validate a relative path within a case directory (rejects absolute paths and `..`).
pub fn validate_relative_path(label: &str, rel: &str) -> Result<()> {
    if rel.trim().is_empty() {
        return Err(ResearchError::Validation(format!(
            "{label} cannot be empty"
        )));
    }
    let p = Path::new(rel);
    if p.is_absolute() || rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') {
        return Err(ResearchError::Validation(format!(
            "{label} '{rel}' must be a relative path"
        )));
    }
    for comp in rel.split(['/', '\\']) {
        if comp == ".." {
            return Err(ResearchError::Validation(format!(
                "{label} '{rel}' cannot contain '..' traversal"
            )));
        }
    }
    Ok(())
}

/// Reference to an immutable or versioned catalog/manifest belonging to a case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogReference {
    pub ref_id: String,
    pub kind: String,
    pub relative_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_file_sha256: Option<String>,
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl CatalogReference {
    pub fn validate(&self) -> Result<()> {
        if self.ref_id.trim().is_empty() || self.kind.trim().is_empty() {
            return Err(ResearchError::Validation(
                "catalog reference requires non-empty ref_id and kind".into(),
            ));
        }
        validate_relative_path("catalog_ref.relative_path", &self.relative_path)?;
        if let Some(d) = &self.expected_digest {
            if !is_valid_sha256_hex(d) {
                return Err(ResearchError::Validation(format!(
                    "catalog_ref '{}' expected_digest is not a valid 64-char lowercase SHA-256 hex string",
                    self.ref_id
                )));
            }
        }
        if let Some(d) = &self.expected_file_sha256 {
            if !is_valid_sha256_hex(d) {
                return Err(ResearchError::Validation(format!(
                    "catalog_ref '{}' expected_file_sha256 is not a valid 64-char lowercase SHA-256 hex string",
                    self.ref_id
                )));
            }
        }
        Ok(())
    }
}

/// Versioned registration manifest for an investigative case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseManifest {
    pub schema_version: String,
    pub case_id: CaseId,
    pub title: String,
    pub subject: String,
    pub summary: String,
    pub domain: CaseDomain,
    pub status: CaseStatus,
    pub namespace: CaseNamespace,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_utc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_utc: Option<String>,
    #[serde(default)]
    pub epistemic_boundaries: Vec<String>,
    #[serde(default)]
    pub catalog_refs: Vec<CatalogReference>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub trust_limitation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_digest: Option<String>,
}

impl CaseManifest {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != CASE_MANIFEST_SCHEMA_VERSION {
            return Err(ResearchError::Validation(format!(
                "unsupported case manifest schema_version '{}'; expected '{}'",
                self.schema_version, CASE_MANIFEST_SCHEMA_VERSION
            )));
        }
        if self.title.trim().is_empty()
            || self.subject.trim().is_empty()
            || self.summary.trim().is_empty()
        {
            return Err(ResearchError::Validation(format!(
                "case '{}' requires non-empty title, subject, and summary",
                self.case_id
            )));
        }
        if self.namespace.case_id != self.case_id {
            return Err(ResearchError::NamespaceViolation(format!(
                "namespace.case_id '{}' does not match manifest case_id '{}'",
                self.namespace.case_id, self.case_id
            )));
        }
        self.namespace.validate()?;
        if self.epistemic_boundaries.is_empty() {
            return Err(ResearchError::Validation(format!(
                "case '{}' requires at least one explicit epistemic boundary",
                self.case_id
            )));
        }
        if self.trust_limitation.trim().is_empty() {
            return Err(ResearchError::Validation(format!(
                "case '{}' requires an explicit trust_limitation note",
                self.case_id
            )));
        }
        for cref in &self.catalog_refs {
            cref.validate()?;
        }
        if let Some(embedded) = &self.manifest_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(ResearchError::IntegrityMismatch(format!(
                    "case '{}' manifest_digest mismatch: embedded={}, computed={}",
                    self.case_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.manifest_digest = None;
        hash_json(&copy)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.manifest_digest = None;
        self.validate()?;
        self.manifest_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn verify_embedded_digest(&self) -> Result<String> {
        let embedded = self.manifest_digest.as_ref().ok_or_else(|| {
            ResearchError::Validation(format!("case '{}' manifest_digest is unset", self.case_id))
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(ResearchError::IntegrityMismatch(format!(
                "case '{}' manifest_digest mismatch: embedded={}, computed={}",
                self.case_id, embedded, computed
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

/// Deterministic registry guaranteeing unique case IDs and non-overlapping namespaces.
#[derive(Debug, Clone, Default)]
pub struct CaseRegistry {
    cases: BTreeMap<CaseId, CaseManifest>,
    data_dirs: BTreeSet<String>,
    output_dirs: BTreeSet<String>,
}

impl CaseRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, manifest: CaseManifest) -> Result<()> {
        manifest.validate()?;
        if self.cases.contains_key(&manifest.case_id) {
            return Err(ResearchError::Registry(format!(
                "duplicate case_id '{}'",
                manifest.case_id
            )));
        }
        if self.data_dirs.contains(&manifest.namespace.data_dir_name) {
            return Err(ResearchError::NamespaceViolation(format!(
                "data_dir_name '{}' is already claimed by another registered case",
                manifest.namespace.data_dir_name
            )));
        }
        if self
            .output_dirs
            .contains(&manifest.namespace.output_dir_name)
        {
            return Err(ResearchError::NamespaceViolation(format!(
                "output_dir_name '{}' is already claimed by another registered case",
                manifest.namespace.output_dir_name
            )));
        }
        self.data_dirs
            .insert(manifest.namespace.data_dir_name.clone());
        self.output_dirs
            .insert(manifest.namespace.output_dir_name.clone());
        self.cases.insert(manifest.case_id.clone(), manifest);
        Ok(())
    }

    pub fn get(&self, case_id: &str) -> Option<&CaseManifest> {
        self.cases
            .iter()
            .find(|(id, _)| id.as_str() == case_id)
            .map(|(_, m)| m)
    }

    pub fn list(&self) -> Vec<&CaseManifest> {
        self.cases.values().collect()
    }

    pub fn len(&self) -> usize {
        self.cases.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cases.is_empty()
    }

    /// Deterministically discover `<cases_root>/*/case_manifest.json` manifests.
    pub fn discover_from_cases_dir(cases_root: &Path) -> Result<Self> {
        let mut reg = Self::new();
        if !cases_root.exists() {
            return Ok(reg);
        }
        let mut dirs: Vec<_> = std::fs::read_dir(cases_root)?
            .collect::<std::result::Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|e| e.path().is_dir())
            .collect();
        dirs.sort_by_key(|e| e.file_name());

        for entry in dirs {
            let manifest_path = entry.path().join("case_manifest.json");
            if manifest_path.is_file() {
                let manifest = CaseManifest::load_json(&manifest_path)?;
                reg.register(manifest)?;
            }
        }
        Ok(reg)
    }
}
