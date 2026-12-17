//! Separate locator geometry validity from passage-coverage assessment.
//!
//! A geometrically valid crop is not verified support for a claim. Automated
//! tooling may record an explicitly labeled machine-assisted assessment; it
//! must not silently claim human source verification or authenticated review.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};

use super::locator::ImageRegion;

/// Whether the locator's coordinates / references are structurally valid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocatorGeometryValidity {
    Valid,
    Invalid { reason: String },
}

/// Machine-readable assessment of whether a supporting passage is in the crop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PassageCoverageStatus {
    FullyVisible,
    PartiallyVisible,
    Absent,
    Uncertain,
    /// Automated assessment was not performed.
    Unassessed,
    /// System cannot reliably determine coverage; human inspection required.
    RequiresHumanInspection,
}

/// Human / attestation status for visual source verification.
///
/// Programmatic crop generation must not set attested or authenticated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanSourceVerificationStatus {
    PendingHumanInspection,
    HumanReviewAttested,
    Authenticated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PassageCoverageAssessment {
    pub locator_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim_id: Option<String>,
    pub geometry: LocatorGeometryValidity,
    pub passage_coverage: PassageCoverageStatus,
    pub human_source_verification: HumanSourceVerificationStatus,
    /// True when an agent/tool recorded an explicit machine-assisted judgment.
    pub machine_assisted: bool,
    #[serde(default)]
    pub notes: Vec<String>,
}

impl PassageCoverageAssessment {
    /// Conservative default: geometry checked separately; coverage unassessed; human pending.
    pub fn unassessed(locator_id: impl Into<String>, geometry: LocatorGeometryValidity) -> Self {
        Self {
            locator_id: locator_id.into(),
            claim_id: None,
            geometry,
            passage_coverage: PassageCoverageStatus::Unassessed,
            human_source_verification: HumanSourceVerificationStatus::PendingHumanInspection,
            machine_assisted: false,
            notes: vec![
                "Passage coverage not automatically verified; geometry validity ≠ passage support."
                    .into(),
            ],
        }
    }

    /// Fully verified only when geometry is valid AND passage is fully visible.
    /// Unassessed / requires_human never count as passage-verified.
    pub fn is_passage_verified_support(&self) -> bool {
        matches!(self.geometry, LocatorGeometryValidity::Valid)
            && matches!(self.passage_coverage, PassageCoverageStatus::FullyVisible)
    }

    pub fn gate_warning(&self) -> Option<String> {
        if matches!(self.geometry, LocatorGeometryValidity::Valid)
            && matches!(
                self.passage_coverage,
                PassageCoverageStatus::Unassessed
                    | PassageCoverageStatus::RequiresHumanInspection
                    | PassageCoverageStatus::Uncertain
            )
        {
            return Some(format!(
                "locator {}: geometry valid but passage coverage {:?}; not fully passage-verified",
                self.locator_id, self.passage_coverage
            ));
        }
        if matches!(
            self.passage_coverage,
            PassageCoverageStatus::PartiallyVisible | PassageCoverageStatus::Absent
        ) {
            return Some(format!(
                "locator {}: supporting passage coverage {:?}; claim support incomplete",
                self.locator_id, self.passage_coverage
            ));
        }
        None
    }

    pub fn gate_error_for_known_gap(&self) -> Option<String> {
        match self.passage_coverage {
            PassageCoverageStatus::Absent => Some(format!(
                "locator {}: required supporting passage absent from crop",
                self.locator_id
            )),
            PassageCoverageStatus::PartiallyVisible => Some(format!(
                "locator {}: required supporting passage only partially visible in crop",
                self.locator_id
            )),
            _ => None,
        }
    }
}

/// Assess geometry of an image region (bounds / ordering only).
pub fn assess_locator_geometry(region: &ImageRegion) -> LocatorGeometryValidity {
    match super::locator::validate_image_region(region) {
        Ok(()) => LocatorGeometryValidity::Valid,
        Err(e) => LocatorGeometryValidity::Invalid {
            reason: e.to_string(),
        },
    }
}

fn region_area(r: &ImageRegion) -> f64 {
    (r.x1 - r.x0).max(0.0) * (r.y1 - r.y0).max(0.0)
}

fn intersection(a: &ImageRegion, b: &ImageRegion) -> Option<ImageRegion> {
    let x0 = a.x0.max(b.x0);
    let y0 = a.y0.max(b.y0);
    let x1 = a.x1.min(b.x1);
    let y1 = a.y1.min(b.y1);
    if x1 > x0 && y1 > y0 {
        Some(ImageRegion {
            x0,
            y0,
            x1,
            y1,
            coordinate_space: a.coordinate_space.clone(),
            reference_width_px: a.reference_width_px.or(b.reference_width_px),
            reference_height_px: a.reference_height_px.or(b.reference_height_px),
        })
    } else {
        None
    }
}

fn contains_fully(outer: &ImageRegion, inner: &ImageRegion) -> bool {
    outer.x0 <= inner.x0 + 1e-9
        && outer.y0 <= inner.y0 + 1e-9
        && outer.x1 >= inner.x1 - 1e-9
        && outer.y1 >= inner.y1 - 1e-9
}

/// Geometric containment of a declared required-passage region inside a locator crop.
///
/// Used for synthetic/regression tests with known passage boundaries. Does not
/// inspect image pixels and must not be labeled as human verification.
pub fn assess_passage_coverage_by_region(
    locator_region: &ImageRegion,
    required_passage_region: &ImageRegion,
) -> Result<PassageCoverageStatus> {
    if locator_region.coordinate_space != required_passage_region.coordinate_space {
        return Err(NullwakeError::Validation(
            "locator and required-passage regions must share coordinate_space".into(),
        ));
    }
    let geom = assess_locator_geometry(locator_region);
    if !matches!(geom, LocatorGeometryValidity::Valid) {
        return Ok(PassageCoverageStatus::Uncertain);
    }
    let req_area = region_area(required_passage_region);
    if req_area <= 0.0 {
        return Ok(PassageCoverageStatus::Uncertain);
    }
    if contains_fully(locator_region, required_passage_region) {
        return Ok(PassageCoverageStatus::FullyVisible);
    }
    match intersection(locator_region, required_passage_region) {
        None => Ok(PassageCoverageStatus::Absent),
        Some(inter) => {
            let ratio = region_area(&inter) / req_area;
            if ratio < 1e-6 {
                Ok(PassageCoverageStatus::Absent)
            } else if ratio < 0.999 {
                Ok(PassageCoverageStatus::PartiallyVisible)
            } else {
                Ok(PassageCoverageStatus::FullyVisible)
            }
        }
    }
}

/// Build a machine-assisted assessment from declared regions.
///
/// Sets `machine_assisted=true` and keeps human verification pending.
pub fn machine_assisted_region_assessment(
    locator_id: impl Into<String>,
    claim_id: Option<String>,
    locator_region: &ImageRegion,
    required_passage_region: &ImageRegion,
    notes: Vec<String>,
) -> Result<PassageCoverageAssessment> {
    let geometry = assess_locator_geometry(locator_region);
    let passage_coverage =
        assess_passage_coverage_by_region(locator_region, required_passage_region)?;
    let mut notes = notes;
    notes.push(
        "Machine-assisted geometric containment only — not human visual verification \
         and not authenticated review."
            .into(),
    );
    Ok(PassageCoverageAssessment {
        locator_id: locator_id.into(),
        claim_id,
        geometry,
        passage_coverage,
        human_source_verification: HumanSourceVerificationStatus::PendingHumanInspection,
        machine_assisted: true,
        notes,
    })
}

/// Reject attempts to mark human verification from automated extraction paths.
pub fn assert_automation_cannot_attest_human(
    human_flag: bool,
    extraction_is_automated: bool,
) -> Result<()> {
    if extraction_is_automated && human_flag {
        return Err(NullwakeError::Validation(
            "automated extraction cannot invoke or simulate human source verification".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    fn norm(x0: f64, y0: f64, x1: f64, y1: f64) -> ImageRegion {
        ImageRegion {
            x0,
            y0,
            x1,
            y1,
            coordinate_space: "normalized_0_1".into(),
            reference_width_px: Some(100),
            reference_height_px: Some(100),
        }
    }

    #[test]
    fn partial_crop_is_not_fully_visible() {
        let locator = norm(0.1, 0.1, 0.5, 0.3);
        let required = norm(0.1, 0.1, 0.9, 0.3); // extends past locator
        let status = assess_passage_coverage_by_region(&locator, &required).unwrap();
        assert_eq!(status, PassageCoverageStatus::PartiallyVisible);
        let a =
            machine_assisted_region_assessment("LOC-X", None, &locator, &required, vec![]).unwrap();
        assert!(!a.is_passage_verified_support());
        assert!(a.gate_error_for_known_gap().is_some());
    }

    #[test]
    fn full_containment_is_fully_visible_but_human_still_pending() {
        let locator = norm(0.05, 0.05, 0.95, 0.40);
        let required = norm(0.10, 0.10, 0.90, 0.30);
        let a =
            machine_assisted_region_assessment("LOC-Y", None, &locator, &required, vec![]).unwrap();
        assert_eq!(a.passage_coverage, PassageCoverageStatus::FullyVisible);
        assert!(a.is_passage_verified_support());
        assert_eq!(
            a.human_source_verification,
            HumanSourceVerificationStatus::PendingHumanInspection
        );
    }
}
