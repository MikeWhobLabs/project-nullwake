//! Precise, inspectable source-location pointers.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

pub const LOCATOR_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageSemantics {
    /// Zero-based internal page index (PDF/image sequence).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal_index_0: Option<u32>,
    /// One-based displayed page number in a viewer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub displayed_page_1: Option<u32>,
    /// Page number printed on the original document (may differ).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printed_page_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageRegion {
    /// Normalized [0,1] bounding box relative to reference image, or pixel coords.
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub coordinate_space: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_width_px: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_height_px: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceLocator {
    pub schema_version: String,
    pub locator_id: String,
    pub artifact_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<PageSemantics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_or_scan_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_span_start: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_span_end: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paragraph_or_line_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_region: Option<ImageRegion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_language_passage: Option<String>,
    /// `resolved` | `pending_manual_inspection` | `unresolved`
    pub locator_status: String,
    /// Prior locator identity when this record is a corrective revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revises: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl SourceLocator {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != LOCATOR_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported locator schema '{}'",
                self.schema_version
            )));
        }
        if self.locator_id.trim().is_empty() || self.artifact_id.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "locator_id and artifact_id required".into(),
            ));
        }
        // Reject vague non-locators
        if self.page.is_none()
            && self.image_region.is_none()
            && self.text_span_start.is_none()
            && self.paragraph_or_line_id.is_none()
            && self.original_language_passage.is_none()
            && self.locator_status != "pending_manual_inspection"
        {
            return Err(NullwakeError::Validation(
                "locator must specify page, text span, image region, passage, or pending_manual_inspection"
                    .into(),
            ));
        }
        if let (Some(s), Some(e)) = (self.text_span_start, self.text_span_end) {
            if e < s {
                return Err(NullwakeError::Validation(
                    "text_span_end < text_span_start".into(),
                ));
            }
        }
        if let Some(r) = &self.image_region {
            validate_image_region(r)?;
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

pub fn validate_image_region(r: &ImageRegion) -> Result<()> {
    if !(r.x1 >= r.x0 && r.y1 >= r.y0) {
        return Err(NullwakeError::Validation(
            "image region must have x1>=x0 and y1>=y0".into(),
        ));
    }
    match r.coordinate_space.as_str() {
        "normalized_0_1" => {
            for v in [r.x0, r.y0, r.x1, r.y1] {
                if !(0.0..=1.0).contains(&v) {
                    return Err(NullwakeError::Validation(
                        "normalized image region out of [0,1]".into(),
                    ));
                }
            }
        }
        "pixel" => {
            let w = r.reference_width_px.ok_or_else(|| {
                NullwakeError::Validation("pixel regions require reference_width_px".into())
            })?;
            let h = r.reference_height_px.ok_or_else(|| {
                NullwakeError::Validation("pixel regions require reference_height_px".into())
            })?;
            if r.x0 < 0.0 || r.y0 < 0.0 || r.x1 > w as f64 || r.y1 > h as f64 {
                return Err(NullwakeError::Validation(
                    "pixel image region outside reference image bounds".into(),
                ));
            }
        }
        other => {
            return Err(NullwakeError::Validation(format!(
                "unknown image coordinate_space '{other}'"
            )));
        }
    }
    Ok(())
}

/// Create a corrected locator; caller retains the original identity.
pub fn revise_locator(
    original: &SourceLocator,
    new_id: impl Into<String>,
    image_region: Option<ImageRegion>,
    original_language_passage: Option<String>,
    reason: impl Into<String>,
    notes: Option<String>,
) -> Result<SourceLocator> {
    SourceLocator {
        schema_version: LOCATOR_SCHEMA_VERSION.into(),
        locator_id: new_id.into(),
        artifact_id: original.artifact_id.clone(),
        document_id: original.document_id.clone(),
        page: original.page.clone(),
        image_or_scan_id: original.image_or_scan_id.clone(),
        text_span_start: original.text_span_start,
        text_span_end: original.text_span_end,
        paragraph_or_line_id: original.paragraph_or_line_id.clone(),
        image_region,
        original_language_passage,
        locator_status: original.locator_status.clone(),
        revises: Some(original.locator_id.clone()),
        revision_reason: Some(reason.into()),
        notes,
        digest: None,
    }
    .with_digest()
}

pub fn validate_locator(
    locator: &SourceLocator,
    known_artifact_ids: &[String],
    known_page_count: Option<u32>,
) -> Result<()> {
    locator.validate()?;
    if !known_artifact_ids
        .iter()
        .any(|id| id == &locator.artifact_id)
    {
        return Err(NullwakeError::Validation(format!(
            "locator references unknown artifact '{}'",
            locator.artifact_id
        )));
    }
    if let (Some(pages), Some(p)) = (known_page_count, locator.page.as_ref()) {
        if let Some(idx) = p.internal_index_0 {
            if idx >= pages {
                return Err(NullwakeError::Validation(format!(
                    "internal page index {idx} out of range (pages={pages})"
                )));
            }
        }
        if let Some(disp) = p.displayed_page_1 {
            if disp == 0 || disp > pages {
                return Err(NullwakeError::Validation(format!(
                    "displayed page {disp} out of range (pages={pages})"
                )));
            }
        }
    }
    Ok(())
}
