//! Immutable raster provenance and transform lineage records.

use nullwake_research::hash_json;
use serde::{Deserialize, Serialize};

use crate::error::Result;

pub const RASTER_LINEAGE_SCHEMA_VERSION: &str = "1.0.0";

/// Single deterministic operation applied to raster evidence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RasterTransformStep {
    pub step_id: String,
    pub operation: String,
    pub parameters_json: serde_json::Value,
    pub input_digests: Vec<String>,
    pub output_digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// Auditable lineage record binding source artifact SHA-256 digests to a derived raster.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RasterLineage {
    pub schema_version: String,
    pub case_id: String,
    pub output_artifact_id: String,
    pub output_pixel_sha256: String,
    pub source_file_sha256s: Vec<String>,
    pub steps: Vec<RasterTransformStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lineage_digest: Option<String>,
}

impl RasterLineage {
    pub fn new(
        case_id: impl Into<String>,
        output_artifact_id: impl Into<String>,
        output_pixel_sha256: impl Into<String>,
        source_file_sha256s: Vec<String>,
        steps: Vec<RasterTransformStep>,
    ) -> Result<Self> {
        let mut rec = Self {
            schema_version: RASTER_LINEAGE_SCHEMA_VERSION.into(),
            case_id: case_id.into(),
            output_artifact_id: output_artifact_id.into(),
            output_pixel_sha256: output_pixel_sha256.into(),
            source_file_sha256s,
            steps,
            lineage_digest: None,
        };
        rec.lineage_digest = Some(rec.compute_digest()?);
        Ok(rec)
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.lineage_digest = None;
        Ok(hash_json(&copy)?)
    }
}
