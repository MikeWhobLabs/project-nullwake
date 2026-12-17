//! End-to-end supporting-source path validation for staged claims.
//!
//! Claim → Translation? → Transcription → Locator → Artifact → Acquisition
//!
//! Geometry validity, machine passage coverage, and human verification remain distinct.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::evidence::ingest::acquisition::ArtifactKindHint;
use crate::evidence::ingest::ingest_catalog::IngestCatalog;
use crate::evidence::ingest::passage_coverage::{
    assess_locator_geometry, LocatorGeometryValidity, PassageCoverageStatus,
};
use crate::evidence::ingest::review::ReviewState;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SupportingSourcePath {
    pub claim_id: String,
    pub translation_id: Option<String>,
    pub transcription_id: Option<String>,
    pub locator_id: String,
    pub artifact_id: String,
    pub acquisition_id: Option<String>,
    pub locator_passage: Option<String>,
    pub transcription_locator_id: Option<String>,
    pub chain_coherent: bool,
    pub errors: Vec<String>,
}

/// Traverse the active supporting chain for one claim.
pub fn resolve_supporting_source_path(
    cat: &IngestCatalog,
    claim_id: &str,
) -> Result<SupportingSourcePath> {
    let claim = cat
        .candidate_claims
        .get(claim_id)
        .ok_or_else(|| NullwakeError::Validation(format!("missing claim {claim_id}")))?;
    let mut errors = Vec::new();

    let loc = match cat.locators.get(&claim.locator_id) {
        Some(l) => l,
        None => {
            errors.push(format!("claim locator {} missing", claim.locator_id));
            return Ok(SupportingSourcePath {
                claim_id: claim_id.into(),
                translation_id: claim.translation_id.clone(),
                transcription_id: claim.transcription_id.clone(),
                locator_id: claim.locator_id.clone(),
                artifact_id: claim.artifact_id.clone(),
                acquisition_id: None,
                locator_passage: None,
                transcription_locator_id: None,
                chain_coherent: false,
                errors,
            });
        }
    };

    if loc.artifact_id != claim.artifact_id {
        errors.push(format!(
            "locator artifact {} ≠ claim artifact {}",
            loc.artifact_id, claim.artifact_id
        ));
    }
    if !cat.artifacts.contains_key(&claim.artifact_id) {
        errors.push(format!("artifact {} missing", claim.artifact_id));
    }

    let acquisition_id = cat
        .acquisitions
        .values()
        .find(|a| a.artifact_id == claim.artifact_id)
        .map(|a| a.acquisition_id.clone());
    if acquisition_id.is_none() {
        errors.push(format!("no acquisition for artifact {}", claim.artifact_id));
    }

    let mut transcription_locator_id = None;
    if let Some(txid) = &claim.transcription_id {
        match cat.transcriptions.get(txid) {
            None => errors.push(format!("transcription {txid} missing")),
            Some(tx) => {
                transcription_locator_id = Some(tx.locator_id.clone());
                if tx.locator_id != claim.locator_id {
                    errors.push(format!(
                        "transcription {txid} locator {} ≠ claim locator {} \
                         (active chain must share supporting locator)",
                        tx.locator_id, claim.locator_id
                    ));
                }
                if tx.artifact_id != claim.artifact_id {
                    errors.push(format!("transcription {txid} artifact mismatch"));
                }
            }
        }
    } else {
        errors.push("claim missing transcription_id".into());
    }

    if let Some(trid) = &claim.translation_id {
        match cat.translations.get(trid) {
            None => errors.push(format!("translation {trid} missing")),
            Some(tr) => {
                if let Some(txid) = &claim.transcription_id {
                    if &tr.source_transcription_id != txid {
                        errors.push(format!(
                            "translation {trid} source_transcription {} ≠ claim transcription {txid}",
                            tr.source_transcription_id
                        ));
                    }
                }
            }
        }
    }

    if let Some(region) = &loc.image_region {
        if !matches!(
            assess_locator_geometry(region),
            LocatorGeometryValidity::Valid
        ) {
            errors.push(format!("locator {} geometry invalid", loc.locator_id));
        }
    }

    Ok(SupportingSourcePath {
        claim_id: claim_id.into(),
        translation_id: claim.translation_id.clone(),
        transcription_id: claim.transcription_id.clone(),
        locator_id: claim.locator_id.clone(),
        artifact_id: claim.artifact_id.clone(),
        acquisition_id,
        locator_passage: loc.original_language_passage.clone(),
        transcription_locator_id,
        chain_coherent: errors.is_empty(),
        errors,
    })
}

/// Document-date style check: transcription locator must be the claim's supporting locator,
/// and that locator's declared passage must include the required substring (e.g. date text).
pub fn validate_passage_present_in_active_locator(
    cat: &IngestCatalog,
    claim_id: &str,
    required_substring: &str,
) -> Result<()> {
    let path = resolve_supporting_source_path(cat, claim_id)?;
    if !path.chain_coherent {
        return Err(NullwakeError::Validation(format!(
            "incoherent source path for {claim_id}: {}",
            path.errors.join("; ")
        )));
    }
    let passage = path.locator_passage.unwrap_or_default();
    if !passage.contains(required_substring) {
        return Err(NullwakeError::Validation(format!(
            "claim {claim_id} active locator passage lacks required support {required_substring:?}"
        )));
    }
    Ok(())
}

/// Active historical review targets: pending claims on non-synthetic acquisitions.
/// Superseded revision history and synthetic pilot stubs are excluded.
pub fn active_historical_pending_claims(cat: &IngestCatalog) -> Vec<String> {
    let synthetic_artifacts: std::collections::BTreeSet<String> = cat
        .acquisitions
        .values()
        .filter(|a| matches!(a.artifact_kind_hint, ArtifactKindHint::SyntheticFixture))
        .map(|a| a.artifact_id.clone())
        .collect();
    cat.candidate_claims
        .values()
        .filter(|c| {
            matches!(c.review_status, ReviewState::ClaimPendingReview)
                && !synthetic_artifacts.contains(&c.artifact_id)
        })
        .map(|c| c.claim_id.clone())
        .collect()
}

/// Fail closed when a claim's transcription still points at a prior locator that
/// cannot cover a required passage region relative to the claim's current locator region.
pub fn fail_if_transcription_uses_deficient_prior_locator(
    cat: &IngestCatalog,
    claim_id: &str,
    required_passage_region: &crate::evidence::ingest::locator::ImageRegion,
) -> Result<PassageCoverageStatus> {
    let claim = cat
        .candidate_claims
        .get(claim_id)
        .ok_or_else(|| NullwakeError::Validation(format!("missing claim {claim_id}")))?;
    let txid = claim.transcription_id.as_ref().ok_or_else(|| {
        NullwakeError::Validation(format!("claim {claim_id} has no transcription"))
    })?;
    let tx = cat
        .transcriptions
        .get(txid)
        .ok_or_else(|| NullwakeError::Validation(format!("missing transcription {txid}")))?;
    let tx_loc = cat
        .locators
        .get(&tx.locator_id)
        .ok_or_else(|| NullwakeError::Validation(format!("missing locator {}", tx.locator_id)))?;
    let region = tx_loc.image_region.as_ref().ok_or_else(|| {
        NullwakeError::Validation(format!("locator {} has no image region", tx.locator_id))
    })?;
    let cov = crate::evidence::ingest::passage_coverage::assess_passage_coverage_by_region(
        region,
        required_passage_region,
    )?;
    if matches!(
        cov,
        PassageCoverageStatus::Absent | PassageCoverageStatus::PartiallyVisible
    ) {
        return Err(NullwakeError::Validation(format!(
            "claim {claim_id} transcription {txid} still references locator {} whose crop \
             does not fully cover the required supporting passage ({cov:?})",
            tx.locator_id
        )));
    }
    // Also require locator identity match for a coherent active chain.
    if tx.locator_id != claim.locator_id {
        return Err(NullwakeError::Validation(format!(
            "claim {claim_id} locator {} ≠ transcription locator {}",
            claim.locator_id, tx.locator_id
        )));
    }
    Ok(cov)
}
