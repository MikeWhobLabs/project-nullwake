//! Candidate claim extraction — proposed, not auto-promoted.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::evidence::epistemic::EpistemicClass;
use crate::evidence::space::LocationQualifier;
use crate::evidence::time::TemporalQualifier;
use crate::evidence::unknown::FieldPresence;
use crate::hashutil::hash_json;

use super::review::ReviewState;

pub const CANDIDATE_CLAIM_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionMethod {
    Manual,
    Assisted,
    AutomatedProposed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandidateClaim {
    pub schema_version: String,
    pub claim_id: String,
    pub artifact_id: String,
    pub locator_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_language_span: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcription_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation_id: Option<String>,
    pub subject: String,
    pub predicate: String,
    pub object_or_value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<String>,
    #[serde(default)]
    pub time_qualifier: FieldPresence<TemporalQualifier>,
    #[serde(default)]
    pub location_qualifier: FieldPresence<LocationQualifier>,
    pub epistemic_class: EpistemicClass,
    pub extraction_method: ExtractionMethod,
    #[serde(default)]
    pub extraction_uncertainty: Vec<String>,
    pub review_status: ReviewState,
    #[serde(default)]
    pub provenance_notes: Vec<String>,
    /// Stable claim identity when `claim_id` is a versioned revision id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_claim_id: Option<String>,
    /// Prior candidate-claim identity this revision corrects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revises: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl CandidateClaim {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != CANDIDATE_CLAIM_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported candidate claim schema '{}'",
                self.schema_version
            )));
        }
        for (name, v) in [
            ("claim_id", &self.claim_id),
            ("artifact_id", &self.artifact_id),
            ("locator_id", &self.locator_id),
            ("subject", &self.subject),
            ("predicate", &self.predicate),
            ("object_or_value", &self.object_or_value),
        ] {
            if v.trim().is_empty() {
                return Err(NullwakeError::Validation(format!("{name} required")));
            }
        }
        // Extraction method does not forbid Reviewed* here. Staging helpers force
        // claim_pending_review; catalog validation requires an attributable human
        // ReviewEvent before Reviewed*/Rejected are accepted.
        if !matches!(
            self.review_status,
            ReviewState::ClaimPendingReview
                | ReviewState::ReviewedWithLimitations
                | ReviewState::Reviewed
                | ReviewState::Rejected
                | ReviewState::Superseded
        ) {
            return Err(NullwakeError::Validation(format!(
                "candidate claim review_status {:?} is not a claim-lifecycle state",
                self.review_status
            )));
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

/// Stage a proposed claim. Always leaves review pending unless caller already set a
/// human-authorized state via review transitions (not via this helper).
pub fn stage_candidate_claim(mut claim: CandidateClaim) -> Result<CandidateClaim> {
    if matches!(
        claim.extraction_method,
        ExtractionMethod::AutomatedProposed | ExtractionMethod::Assisted | ExtractionMethod::Manual
    ) {
        // Force pending for staging helper — promotion requires apply_review_transition.
        if !matches!(
            claim.review_status,
            ReviewState::ClaimPendingReview | ReviewState::Rejected
        ) {
            claim.review_status = ReviewState::ClaimPendingReview;
        }
    }
    claim.provenance_notes.push(
        "Staged candidate only: document reports content; does not establish historical fact."
            .into(),
    );
    claim.with_digest()
}

/// Correct a staged candidate claim; original remains in the catalog under its id.
///
/// Provenance notes are rebuilt for the *current* supporting chain so legacy
/// `locator=` / `transcription=` lines from earlier revisions are not carried forward
/// as if they were still active.
pub fn correct_candidate_claim(
    original: &CandidateClaim,
    new_id: impl Into<String>,
    locator_id: impl Into<String>,
    subject: impl Into<String>,
    object_or_value: impl Into<String>,
    reason: impl Into<String>,
    transcription_id: Option<String>,
    translation_id: Option<String>,
    extra_uncertainty: Vec<String>,
) -> Result<CandidateClaim> {
    let stable = original
        .stable_claim_id
        .clone()
        .unwrap_or_else(|| original.claim_id.clone());
    let mut uncertainty = original.extraction_uncertainty.clone();
    uncertainty.extend(extra_uncertainty);
    let new_locator = locator_id.into();
    let new_tx = transcription_id.or_else(|| original.transcription_id.clone());
    let new_tr = translation_id.or_else(|| original.translation_id.clone());
    let notes = vec![
        format!("artifact={}", original.artifact_id),
        format!("current_supporting_locator={new_locator}"),
        format!("previous_d037_locator={}", original.locator_id),
        format!(
            "current_transcription={}",
            new_tx.as_deref().unwrap_or("(none)")
        ),
        format!(
            "previous_transcription={}",
            original.transcription_id.as_deref().unwrap_or("(none)")
        ),
        format!(
            "current_translation={}",
            new_tr.as_deref().unwrap_or("(none)")
        ),
        format!(
            "previous_translation={}",
            original.translation_id.as_deref().unwrap_or("(none)")
        ),
        format!("revises_claim={}", original.claim_id),
        "Lineage: Claim → Translation? → Transcription → Locator → Artifact → Acquisition → Host"
            .into(),
        "Staged candidate only: document reports content; does not establish historical fact."
            .into(),
    ];
    // Bypass stage_candidate_claim's extra boilerplate push — notes already complete.
    let claim = CandidateClaim {
        schema_version: CANDIDATE_CLAIM_SCHEMA_VERSION.into(),
        claim_id: new_id.into(),
        artifact_id: original.artifact_id.clone(),
        locator_id: new_locator,
        original_language_span: original.original_language_span.clone(),
        transcription_id: new_tx,
        translation_id: new_tr,
        subject: subject.into(),
        predicate: original.predicate.clone(),
        object_or_value: object_or_value.into(),
        units: original.units.clone(),
        time_qualifier: original.time_qualifier.clone(),
        location_qualifier: original.location_qualifier.clone(),
        epistemic_class: original.epistemic_class,
        extraction_method: ExtractionMethod::Assisted,
        extraction_uncertainty: uncertainty,
        review_status: ReviewState::ClaimPendingReview,
        provenance_notes: notes,
        stable_claim_id: Some(stable),
        revises: Some(original.claim_id.clone()),
        revision_reason: Some(reason.into()),
        digest: None,
    };
    claim.with_digest()
}
