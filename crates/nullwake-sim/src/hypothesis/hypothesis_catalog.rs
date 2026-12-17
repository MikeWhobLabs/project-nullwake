//! Hypothesis + prediction-set catalog (isolated from evidence and physics).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::{hash_bytes, hash_json};

use super::hypothesis_def::Hypothesis;
use super::prediction::PredictionSet;

pub const HYPOTHESIS_CATALOG_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HypothesisCatalogManifest {
    pub schema_version: String,
    pub catalog_digest: String,
    pub hypothesis_count: usize,
    pub prediction_set_count: usize,
    pub integrity_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
}

impl HypothesisCatalogManifest {
    pub const INTEGRITY_NOTE: &'static str =
        "Content digests establish integrity against a known digest only. \
         They do not prove analyst blindness, authenticated authorship, or hypothesis truth.";

    pub fn from_catalog(catalog: &HypothesisCatalog) -> Result<Self> {
        Ok(Self {
            schema_version: HYPOTHESIS_CATALOG_SCHEMA_VERSION.into(),
            catalog_digest: catalog.compute_digest()?,
            hypothesis_count: catalog.hypotheses.len(),
            prediction_set_count: catalog.prediction_sets.len(),
            integrity_note: Self::INTEGRITY_NOTE.into(),
            trust_root: catalog.trust_root.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HypothesisCatalog {
    pub schema_version: String,
    pub catalog_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub hypotheses: BTreeMap<String, Hypothesis>,
    #[serde(default)]
    pub prediction_sets: BTreeMap<String, PredictionSet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_digest: Option<String>,
}

impl HypothesisCatalog {
    pub fn new(catalog_id: impl Into<String>) -> Self {
        Self {
            schema_version: HYPOTHESIS_CATALOG_SCHEMA_VERSION.into(),
            catalog_id: catalog_id.into(),
            title: None,
            hypotheses: BTreeMap::new(),
            prediction_sets: BTreeMap::new(),
            trust_root: None,
            catalog_digest: None,
        }
    }

    pub fn insert_hypothesis(&mut self, h: Hypothesis) -> Result<()> {
        let h = h.with_digest()?;
        if self.hypotheses.contains_key(&h.hypothesis_id) {
            return Err(NullwakeError::Validation(format!(
                "duplicate hypothesis_id '{}'",
                h.hypothesis_id
            )));
        }
        self.hypotheses.insert(h.hypothesis_id.clone(), h);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_prediction_set(&mut self, set: PredictionSet) -> Result<()> {
        let set = set.with_digest()?;
        if self.prediction_sets.contains_key(&set.prediction_set_id) {
            return Err(NullwakeError::Validation(format!(
                "duplicate prediction_set_id '{}'",
                set.prediction_set_id
            )));
        }
        if !self.hypotheses.contains_key(&set.hypothesis_id) {
            return Err(NullwakeError::Validation(format!(
                "prediction set references unknown hypothesis '{}'",
                set.hypothesis_id
            )));
        }
        self.prediction_sets
            .insert(set.prediction_set_id.clone(), set);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.catalog_digest = None;
        hash_json(&c)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.catalog_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn to_json_bytes(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec_pretty(self)?)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        let bytes = self.to_json_bytes()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)?;
        Ok(())
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn verify_manifest(&self, manifest: &HypothesisCatalogManifest) -> Result<bool> {
        let d = self.compute_digest()?;
        Ok(d == manifest.catalog_digest
            && manifest.hypothesis_count == self.hypotheses.len()
            && manifest.prediction_set_count == self.prediction_sets.len())
    }

    pub fn bytes_digest(&self) -> Result<String> {
        Ok(hash_bytes(&self.to_json_bytes()?))
    }
}
