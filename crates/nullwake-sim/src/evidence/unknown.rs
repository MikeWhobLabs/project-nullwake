//! Distinctions among known, approximate, missing, unavailable, and negative values.
//!
//! Missing evidence must not automatically become evidence of absence.

use serde::{Deserialize, Serialize};

/// How a field relates to available information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresenceKind {
    /// A concrete value is known.
    Known,
    /// A value is known only approximately (see accompanying qualifier).
    Approximate,
    /// A source explicitly reports that something was absent.
    ExplicitlyAbsent,
    /// A relevant field was not recorded in the source.
    NotRecorded,
    /// The source itself is unavailable or inaccessible.
    SourceUnavailable,
    /// An observation was attempted but yielded no detection.
    /// Requires explicit observational context on the evidence record.
    NegativeObservation,
    /// Available records contradict each other for this field.
    Contradictory,
    /// The field is not applicable in this context.
    NotApplicable,
    /// Information is unknown for an unspecified reason.
    Unknown,
}

/// Wrapper that never collapses distinct absences into a single null.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldPresence<T> {
    Known(T),
    Approximate {
        value: T,
        notes: Option<String>,
    },
    ExplicitlyAbsent {
        notes: Option<String>,
    },
    NotRecorded {
        notes: Option<String>,
    },
    SourceUnavailable {
        notes: Option<String>,
    },
    /// Negative finding with required observational context description.
    NegativeObservation {
        observational_context: String,
        notes: Option<String>,
    },
    Contradictory {
        notes: Option<String>,
    },
    NotApplicable {
        notes: Option<String>,
    },
    Unknown {
        notes: Option<String>,
    },
}

impl<T> FieldPresence<T> {
    pub fn presence_kind(&self) -> PresenceKind {
        match self {
            Self::Known(_) => PresenceKind::Known,
            Self::Approximate { .. } => PresenceKind::Approximate,
            Self::ExplicitlyAbsent { .. } => PresenceKind::ExplicitlyAbsent,
            Self::NotRecorded { .. } => PresenceKind::NotRecorded,
            Self::SourceUnavailable { .. } => PresenceKind::SourceUnavailable,
            Self::NegativeObservation { .. } => PresenceKind::NegativeObservation,
            Self::Contradictory { .. } => PresenceKind::Contradictory,
            Self::NotApplicable { .. } => PresenceKind::NotApplicable,
            Self::Unknown { .. } => PresenceKind::Unknown,
        }
    }

    pub fn is_known_or_approximate(&self) -> bool {
        matches!(self, Self::Known(_) | Self::Approximate { .. })
    }

    /// Documentary gap — not a negative observation.
    pub fn is_documentary_gap(&self) -> bool {
        matches!(
            self,
            Self::NotRecorded { .. } | Self::SourceUnavailable { .. } | Self::Unknown { .. }
        )
    }

    pub fn as_known(&self) -> Option<&T> {
        match self {
            Self::Known(v) => Some(v),
            Self::Approximate { value, .. } => Some(value),
            _ => None,
        }
    }
}

impl<T> Default for FieldPresence<T> {
    fn default() -> Self {
        Self::Unknown { notes: None }
    }
}
