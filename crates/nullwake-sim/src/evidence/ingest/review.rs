//! Explicit review lifecycle — automated tests ≠ human review.
//!
//! Three distinct levels (do not conflate):
//! 1. Pending human review — no attributable review event yet
//! 2. Recorded/attested review — human_reviewer=true + actor_label via apply_review_transition
//! 3. Authenticated human review — requires an external trust root (not available by default)
//!
//! Without a real authentication mechanism, Reviewed* states are at most recorded/attested.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

pub const REVIEW_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    Acquired,
    AwaitingSourceIdentification,
    AwaitingTranscription,
    TranscriptionPendingReview,
    TranslationPendingReview,
    ClaimPendingReview,
    ReviewedWithLimitations,
    /// Recorded human review (requires ReviewEvent with human_reviewer=true).
    /// Not authenticated identity unless attestation_level == Authenticated.
    Reviewed,
    Rejected,
    Superseded,
}

/// How strongly a review event asserts reviewer identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewAttestationLevel {
    /// No review decision yet (used by classifiers; events themselves are never Pending).
    Pending,
    /// Actor label + human_reviewer recorded; not cryptographic proof of identity.
    RecordedAttested,
    /// External authenticated trust root verified — not granted by default tooling.
    Authenticated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewEvent {
    pub schema_version: String,
    pub event_id: String,
    pub subject_kind: String,
    pub subject_id: String,
    pub from_state: ReviewState,
    pub to_state: ReviewState,
    pub reason: String,
    /// Recorded actor label — not cryptographic proof of identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_label: Option<String>,
    /// Must be true to enter Reviewed / ReviewedWithLimitations for historical claims.
    pub human_reviewer: bool,
    /// Attestation strength. `apply_review_transition` never emits Authenticated.
    #[serde(default = "default_attestation")]
    pub attestation_level: ReviewAttestationLevel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_timestamp_utc: Option<String>,
    #[serde(default)]
    pub trust_limitation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

fn default_attestation() -> ReviewAttestationLevel {
    ReviewAttestationLevel::RecordedAttested
}

impl ReviewEvent {
    pub fn with_digest(mut self) -> Result<Self> {
        if self.trust_limitation.trim().is_empty() {
            self.trust_limitation = match self.attestation_level {
                ReviewAttestationLevel::Authenticated => {
                    "Authenticated review: external trust root verified for this event.".into()
                }
                ReviewAttestationLevel::RecordedAttested => {
                    "Recorded/attested review only: actor_label is a recorded claim, \
                     not cryptographic proof of reviewer identity."
                        .into()
                }
                ReviewAttestationLevel::Pending => "No review attestation present.".into(),
            };
        }
        let mut c = self.clone();
        c.digest = None;
        self.digest = Some(hash_json(&c)?);
        Ok(self)
    }
}

/// Classify the strongest attestation available for a subject in a catalog event list.
pub fn classify_review_attestation(
    subject_id: &str,
    review_status: ReviewState,
    events: &[ReviewEvent],
) -> ReviewAttestationLevel {
    if !matches!(
        review_status,
        ReviewState::Reviewed | ReviewState::ReviewedWithLimitations
    ) {
        return ReviewAttestationLevel::Pending;
    }
    let mut best = ReviewAttestationLevel::Pending;
    for ev in events {
        if ev.subject_id != subject_id || !ev.human_reviewer {
            continue;
        }
        if !matches!(
            ev.to_state,
            ReviewState::Reviewed | ReviewState::ReviewedWithLimitations
        ) {
            continue;
        }
        match ev.attestation_level {
            ReviewAttestationLevel::Authenticated => {
                return ReviewAttestationLevel::Authenticated;
            }
            ReviewAttestationLevel::RecordedAttested => {
                best = ReviewAttestationLevel::RecordedAttested;
            }
            ReviewAttestationLevel::Pending => {}
        }
    }
    best
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewDecision {
    pub event: ReviewEvent,
}

fn transition_allowed(from: ReviewState, to: ReviewState) -> bool {
    use ReviewState::*;
    matches!(
        (from, to),
        (Acquired, AwaitingSourceIdentification)
            | (Acquired, AwaitingTranscription)
            | (Acquired, Rejected)
            | (AwaitingSourceIdentification, AwaitingTranscription)
            | (AwaitingSourceIdentification, Rejected)
            | (AwaitingTranscription, TranscriptionPendingReview)
            | (AwaitingTranscription, Rejected)
            | (TranscriptionPendingReview, TranslationPendingReview)
            | (TranscriptionPendingReview, ClaimPendingReview)
            | (TranscriptionPendingReview, ReviewedWithLimitations)
            | (TranscriptionPendingReview, Reviewed)
            | (TranscriptionPendingReview, Rejected)
            | (TranscriptionPendingReview, Superseded)
            | (TranslationPendingReview, ClaimPendingReview)
            | (TranslationPendingReview, ReviewedWithLimitations)
            | (TranslationPendingReview, Reviewed)
            | (TranslationPendingReview, Rejected)
            | (TranslationPendingReview, Superseded)
            | (ClaimPendingReview, ReviewedWithLimitations)
            | (ClaimPendingReview, Reviewed)
            | (ClaimPendingReview, Rejected)
            | (ClaimPendingReview, Superseded)
            | (ReviewedWithLimitations, Superseded)
            | (ReviewedWithLimitations, Rejected)
            | (Reviewed, Superseded)
            | (Reviewed, Rejected)
    )
}

/// Apply a review transition. Entering Reviewed* for historical material requires human_reviewer.
pub fn apply_review_transition(
    from: ReviewState,
    to: ReviewState,
    subject_kind: impl Into<String>,
    subject_id: impl Into<String>,
    reason: impl Into<String>,
    actor_label: Option<String>,
    human_reviewer: bool,
    review_timestamp_utc: Option<String>,
    event_id: impl Into<String>,
) -> Result<ReviewEvent> {
    if !transition_allowed(from, to) {
        return Err(NullwakeError::Validation(format!(
            "unauthorized review transition {:?} → {:?}",
            from, to
        )));
    }
    if matches!(
        to,
        ReviewState::Reviewed | ReviewState::ReviewedWithLimitations | ReviewState::Rejected
    ) && !human_reviewer
    {
        return Err(NullwakeError::Validation(
            "cannot mark Reviewed/ReviewedWithLimitations/Rejected without human_reviewer=true \
             (automated acquisition/transcription/translation/extraction/tests do not \
              constitute human review)"
                .into(),
        ));
    }
    if human_reviewer
        && actor_label
            .as_ref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
    {
        return Err(NullwakeError::Validation(
            "human_reviewer requires non-empty actor_label (recorded/attested claim, \
             not authenticated identity)"
                .into(),
        ));
    }
    let reason = reason.into();
    if reason.trim().is_empty() {
        return Err(NullwakeError::Validation(
            "review transition requires reason".into(),
        ));
    }
    // Dedicated transition API records attestation only — never authenticated identity.
    let attestation_level = if human_reviewer {
        ReviewAttestationLevel::RecordedAttested
    } else {
        ReviewAttestationLevel::Pending
    };
    ReviewEvent {
        schema_version: REVIEW_SCHEMA_VERSION.into(),
        event_id: event_id.into(),
        subject_kind: subject_kind.into(),
        subject_id: subject_id.into(),
        from_state: from,
        to_state: to,
        reason,
        actor_label,
        human_reviewer,
        attestation_level,
        review_timestamp_utc,
        trust_limitation: String::new(),
        digest: None,
    }
    .with_digest()
}
