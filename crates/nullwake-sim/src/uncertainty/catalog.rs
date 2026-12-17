//! Deterministic uncertainty catalog — isolated from evidence content and physics.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_bytes;

use super::constraint::AdmissibilityConstraint;
use super::dependency::DependencyDeclaration;
use super::model::{ModelId, UncertaintyModel};
use super::validation::{validate_uncertainty_catalog, UncValidationReport};

pub const UNC_CATALOG_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncertaintyCatalogManifest {
    pub schema_version: String,
    pub catalog_digest: String,
    pub model_count: usize,
    pub dependency_count: usize,
    pub constraint_count: usize,
    pub integrity_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
}

impl UncertaintyCatalogManifest {
    pub const INTEGRITY_NOTE: &'static str =
        "Content digests establish integrity against a known digest only. \
         They do not establish authenticity of assumptions or credibility of \
         underlying evidence. No authenticated trust root is configured for M6B \
         synthetic uncertainty catalogs unless trust_root is explicitly set.";

    pub fn from_catalog(cat: &UncertaintyCatalog) -> Result<Self> {
        Ok(Self {
            schema_version: UNC_CATALOG_SCHEMA_VERSION.into(),
            catalog_digest: cat.compute_digest()?,
            model_count: cat.models.len(),
            dependency_count: cat.dependencies.len(),
            constraint_count: cat.constraints.len(),
            integrity_note: Self::INTEGRITY_NOTE.into(),
            trust_root: cat.trust_root.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UncertaintyCatalog {
    pub schema_version: String,
    pub catalog_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional reference to an M6A evidence catalog id (read-only association).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_catalog_ref: Option<String>,
    #[serde(default)]
    pub models: BTreeMap<ModelId, UncertaintyModel>,
    #[serde(default)]
    pub dependencies: BTreeMap<String, DependencyDeclaration>,
    #[serde(default)]
    pub constraints: BTreeMap<String, AdmissibilityConstraint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_digest: Option<String>,
}

impl UncertaintyCatalog {
    pub fn new(catalog_id: impl Into<String>) -> Self {
        Self {
            schema_version: UNC_CATALOG_SCHEMA_VERSION.into(),
            catalog_id: catalog_id.into(),
            title: None,
            evidence_catalog_ref: None,
            models: BTreeMap::new(),
            dependencies: BTreeMap::new(),
            constraints: BTreeMap::new(),
            trust_root: None,
            catalog_digest: None,
        }
    }

    pub fn insert_model(&mut self, model: UncertaintyModel) -> Result<()> {
        let model = model.with_digest()?;
        if self.models.contains_key(&model.model_id) {
            return Err(NullwakeError::Validation(format!(
                "duplicate model_id '{}'",
                model.model_id
            )));
        }
        if let Some(prev) = &model.revises {
            if !self.models.contains_key(prev) {
                return Err(NullwakeError::Validation(format!(
                    "revises unknown model '{prev}'"
                )));
            }
        }
        self.models.insert(model.model_id.clone(), model);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_dependency(&mut self, dep: DependencyDeclaration) -> Result<()> {
        let dep = dep.with_digest()?;
        if self.dependencies.contains_key(&dep.dependency_id) {
            return Err(NullwakeError::Validation(format!(
                "duplicate dependency_id '{}'",
                dep.dependency_id
            )));
        }
        self.dependencies.insert(dep.dependency_id.clone(), dep);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_constraint(&mut self, c: AdmissibilityConstraint) -> Result<()> {
        let c = c.with_digest()?;
        if self.constraints.contains_key(&c.constraint_id) {
            return Err(NullwakeError::Validation(format!(
                "duplicate constraint_id '{}'",
                c.constraint_id
            )));
        }
        self.constraints.insert(c.constraint_id.clone(), c);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn validate(&self) -> Result<UncValidationReport> {
        validate_uncertainty_catalog(self)
    }

    pub fn canonical_bytes(&self) -> Result<Vec<u8>> {
        let mut c = self.clone();
        c.catalog_digest = None;
        Ok(serde_json::to_vec(&c)?)
    }

    pub fn compute_digest(&self) -> Result<String> {
        Ok(hash_bytes(&self.canonical_bytes()?))
    }

    pub fn with_digest(mut self) -> Result<Self> {
        let r = self.validate()?;
        if !r.ok {
            return Err(NullwakeError::Validation(format!(
                "uncertainty catalog validation failed: {} issues",
                r.issues.len()
            )));
        }
        self.catalog_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn verify_manifest(&self, trusted: &UncertaintyCatalogManifest) -> Result<()> {
        let cur = UncertaintyCatalogManifest::from_catalog(self)?;
        if cur.catalog_digest != trusted.catalog_digest {
            return Err(NullwakeError::Validation(format!(
                "uncertainty catalog digest mismatch: {} != trusted {}",
                cur.catalog_digest, trusted.catalog_digest
            )));
        }
        Ok(())
    }

    pub fn to_json_pretty(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        std::fs::write(path, self.to_json_pretty()?)?;
        Ok(())
    }

    pub fn read_json(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&text)?)
    }

    pub fn report(&self) -> Result<String> {
        let mut lines = Vec::new();
        lines.push(format!("# Uncertainty report: {}", self.catalog_id));
        if let Some(t) = &self.title {
            lines.push(format!("title: {t}"));
        }
        if let Some(e) = &self.evidence_catalog_ref {
            lines.push(format!("evidence_catalog_ref: {e} (read-only association)"));
        }
        lines.push(format!("catalog_digest: {}", self.compute_digest()?));
        lines.push(UncertaintyCatalogManifest::INTEGRITY_NOTE.into());
        lines.push("## Models".into());
        for m in self.models.values() {
            lines.push(format!(
                "- {} quantity={} kind={:?} hyp={} repr={}",
                m.model_id,
                m.quantity_id,
                m.uncertainty_kind,
                m.hypothetical,
                match &m.representation {
                    super::model::UncertaintyRepresentation::Unknown { .. } => "unknown",
                    super::model::UncertaintyRepresentation::BoundedInterval { .. } => "interval",
                    super::model::UncertaintyRepresentation::ProbabilityDistribution {
                        distribution,
                    } => match distribution.family() {
                        super::distribution::DistributionFamily::Uniform => "uniform",
                        super::distribution::DistributionFamily::Triangular => "triangular",
                        super::distribution::DistributionFamily::Normal => "normal",
                        super::distribution::DistributionFamily::DiscreteWeighted => {
                            "discrete_weighted"
                        }
                    },
                    super::model::UncertaintyRepresentation::UnweightedAlternatives { .. } => {
                        "unweighted_alternatives"
                    }
                    super::model::UncertaintyRepresentation::WeightedAlternatives { .. } => {
                        "weighted_alternatives"
                    }
                    super::model::UncertaintyRepresentation::ModelAlternatives { .. } => {
                        "model_alternatives"
                    }
                }
            ));
        }
        lines.push("## Dependencies".into());
        for d in self.dependencies.values() {
            lines.push(format!(
                "- {} {:?} {} ↔ {}",
                d.dependency_id, d.kind, d.quantity_a, d.quantity_b
            ));
        }
        lines.push("## Constraints".into());
        for c in self.constraints.values() {
            lines.push(format!("- {} {:?}", c.constraint_id, c.definition));
        }
        Ok(lines.join("\n"))
    }
}
