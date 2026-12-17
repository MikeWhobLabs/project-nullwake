//! Ingest catalog validation.

use serde::{Deserialize, Serialize};

use crate::error::Result;

use super::ingest_catalog::IngestCatalog;
use super::locator::validate_locator;
use super::passage_coverage::{
    assess_locator_geometry, PassageCoverageAssessment, PassageCoverageStatus,
};
use super::review::{classify_review_attestation, ReviewAttestationLevel, ReviewState};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IngestValidationReport {
    pub ok: bool,
    #[serde(default)]
    pub errors: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub pending_human_review_count: usize,
    /// Geometry-only checks never imply passage verification.
    #[serde(default)]
    pub locator_geometry_valid_count: usize,
    #[serde(default)]
    pub passage_coverage_unassessed_count: usize,
    #[serde(default)]
    pub passage_assessments: Vec<PassageCoverageAssessment>,
}

fn has_human_review_event(cat: &IngestCatalog, subject_id: &str, to_state: ReviewState) -> bool {
    cat.review_events.iter().any(|ev| {
        ev.subject_kind == "candidate_claim"
            && ev.subject_id == subject_id
            && ev.to_state == to_state
            && ev.human_reviewer
            && matches!(
                ev.attestation_level,
                ReviewAttestationLevel::RecordedAttested | ReviewAttestationLevel::Authenticated
            )
    })
}

fn validate_review_event_history(cat: &IngestCatalog, errors: &mut Vec<String>) {
    let mut seen_ids = std::collections::BTreeSet::new();
    let mut prior: std::collections::BTreeMap<String, ReviewState> =
        std::collections::BTreeMap::new();
    let mut projected: std::collections::BTreeMap<String, ReviewState> =
        std::collections::BTreeMap::new();

    for ev in &cat.review_events {
        if !seen_ids.insert(ev.event_id.clone()) {
            errors.push(format!("duplicate review event_id '{}'", ev.event_id));
        }
        if matches!(ev.attestation_level, ReviewAttestationLevel::Authenticated)
            && cat.trust_root.is_none()
        {
            errors.push(format!(
                "review event {} claims Authenticated attestation without catalog trust_root",
                ev.event_id
            ));
        }
        if ev.subject_kind != "candidate_claim" {
            continue;
        }
        if !cat.candidate_claims.contains_key(&ev.subject_id) {
            errors.push(format!(
                "review event {} targets unknown candidate claim {}",
                ev.event_id, ev.subject_id
            ));
            continue;
        }
        if let Some(prev) = prior.get(&ev.subject_id) {
            if *prev != ev.from_state {
                errors.push(format!(
                    "conflicting review history for {}: event {} from_state {:?} ≠ prior to_state {:?}",
                    ev.subject_id, ev.event_id, ev.from_state, prev
                ));
            }
        }
        prior.insert(ev.subject_id.clone(), ev.to_state);
        projected.insert(ev.subject_id.clone(), ev.to_state);
    }

    for (subject_id, projected_state) in &projected {
        if let Some(claim) = cat.candidate_claims.get(subject_id) {
            if claim.review_status != *projected_state {
                errors.push(format!(
                    "candidate {subject_id} review_status {:?} out of sync with review-event projection {:?} \
                     (run reconcile_candidate_claim_review_projections)",
                    claim.review_status, projected_state
                ));
            }
        }
    }
}

pub fn validate_ingest_catalog(cat: &IngestCatalog) -> Result<IngestValidationReport> {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let artifact_ids: Vec<String> = cat.artifacts.keys().cloned().collect();

    for a in cat.artifacts.values() {
        if let Err(e) = a.validate() {
            errors.push(format!("artifact {}: {e}", a.artifact_id));
        }
    }
    for acq in cat.acquisitions.values() {
        if let Err(e) = acq.validate() {
            errors.push(format!("acquisition {}: {e}", acq.acquisition_id));
        }
        if !cat.artifacts.contains_key(&acq.artifact_id) {
            errors.push(format!(
                "acquisition {} missing artifact {}",
                acq.acquisition_id, acq.artifact_id
            ));
        }
    }
    let mut geometry_valid = 0usize;
    let mut passage_unassessed = 0usize;
    let mut passage_assessments = Vec::new();
    for loc in cat.locators.values() {
        if let Err(e) = validate_locator(loc, &artifact_ids, None) {
            errors.push(format!("locator {}: {e}", loc.locator_id));
        } else {
            geometry_valid += 1;
        }
        // Default: geometry may be valid while passage coverage remains unassessed.
        // Callers may attach explicit machine-assisted assessments separately.
        if let Some(region) = &loc.image_region {
            let geom = assess_locator_geometry(region);
            let assessment = PassageCoverageAssessment::unassessed(&loc.locator_id, geom);
            if let Some(w) = assessment.gate_warning() {
                warnings.push(w);
            }
            if matches!(
                assessment.passage_coverage,
                PassageCoverageStatus::Unassessed | PassageCoverageStatus::RequiresHumanInspection
            ) {
                passage_unassessed += 1;
            }
            passage_assessments.push(assessment);
        }
    }
    for t in cat.transcriptions.values() {
        if let Err(e) = t.validate() {
            errors.push(format!("transcription {}: {e}", t.transcription_id));
        }
    }
    for t in cat.translations.values() {
        if let Err(e) = t.validate() {
            errors.push(format!("translation {}: {e}", t.translation_id));
        }
    }
    validate_review_event_history(cat, &mut errors);

    let mut pending = 0usize;
    for c in cat.candidate_claims.values() {
        if let Err(e) = c.validate() {
            errors.push(format!("candidate {}: {e}", c.claim_id));
        }
        if matches!(c.review_status, ReviewState::ClaimPendingReview) {
            pending += 1;
        }
        if matches!(
            c.review_status,
            ReviewState::Reviewed | ReviewState::ReviewedWithLimitations | ReviewState::Rejected
        ) {
            if matches!(
                c.review_status,
                ReviewState::Reviewed | ReviewState::ReviewedWithLimitations
            ) && !has_human_review_event(cat, &c.claim_id, c.review_status)
            {
                errors.push(format!(
                    "candidate {} marked {:?} without attributable human review event \
                     (recorded/attested or authenticated)",
                    c.claim_id, c.review_status
                ));
            }
            if matches!(c.review_status, ReviewState::Rejected) {
                let has_reject = cat.review_events.iter().any(|ev| {
                    ev.subject_kind == "candidate_claim"
                        && ev.subject_id == c.claim_id
                        && ev.to_state == ReviewState::Rejected
                        && ev.human_reviewer
                });
                if !has_reject {
                    errors.push(format!(
                        "candidate {} marked Rejected without attributable human rejection event",
                        c.claim_id
                    ));
                }
            }
            let level =
                classify_review_attestation(&c.claim_id, c.review_status, &cat.review_events);
            if matches!(level, ReviewAttestationLevel::Authenticated) && cat.trust_root.is_none() {
                errors.push(format!(
                    "candidate {} claims authenticated review without catalog trust_root",
                    c.claim_id
                ));
            }
            if matches!(
                c.review_status,
                ReviewState::Reviewed | ReviewState::ReviewedWithLimitations
            ) && matches!(level, ReviewAttestationLevel::RecordedAttested)
            {
                warnings.push(format!(
                    "candidate {}: review is recorded/attested only — not authenticated identity",
                    c.claim_id
                ));
            }
        }
    }

    // Two acquisitions may share artifact_id (duplicate content) — OK.
    // Warn if many secondary quotes without lineage edges.
    if cat.edges.is_empty() && cat.translations.len() > 1 {
        warnings.push(
            "multiple translations with empty provenance edges — lineage may be incomplete".into(),
        );
    }

    Ok(IngestValidationReport {
        ok: errors.is_empty(),
        errors,
        warnings,
        pending_human_review_count: pending,
        locator_geometry_valid_count: geometry_valid,
        passage_coverage_unassessed_count: passage_unassessed,
        passage_assessments,
    })
}

/// Merge explicit machine-assisted passage assessments into a validation report.
///
/// Known missing passage coverage becomes a validation error. Geometry-valid +
/// unassessed remains a warning only (never silently treated as verified).
pub fn apply_passage_assessments(
    mut report: IngestValidationReport,
    assessments: &[PassageCoverageAssessment],
) -> IngestValidationReport {
    for a in assessments {
        if let Some(err) = a.gate_error_for_known_gap() {
            report.errors.push(err);
        } else if let Some(w) = a.gate_warning() {
            if !report.warnings.iter().any(|x| x == &w) {
                report.warnings.push(w);
            }
        }
        // Replace unassessed placeholder for this locator if present.
        if let Some(slot) = report
            .passage_assessments
            .iter_mut()
            .find(|p| p.locator_id == a.locator_id)
        {
            *slot = a.clone();
        } else {
            report.passage_assessments.push(a.clone());
        }
    }
    report.passage_coverage_unassessed_count = report
        .passage_assessments
        .iter()
        .filter(|a| {
            matches!(
                a.passage_coverage,
                PassageCoverageStatus::Unassessed | PassageCoverageStatus::RequiresHumanInspection
            )
        })
        .count();
    report.ok = report.errors.is_empty();
    report
}
