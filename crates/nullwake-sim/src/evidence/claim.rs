//! Structured claims — propositions supported, disputed, or left unresolved.
//!
//! A claim status describes the evidentiary record, not objective truth.
//! No numerical confidence scores. No automatic ranking by source category.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

use super::epistemic::EpistemicClass;
use super::record::EvidenceId;
use super::space::LocationQualifier;
use super::time::TemporalQualifier;
use super::unknown::FieldPresence;

pub const CLAIM_SCHEMA_VERSION: &str = "1.0.0";

pub type ClaimId = String;

/// Predicate / claim type for structured comparison.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaimType {
    Categorical,
    Measurement,
    Temporal,
    Spatial,
    BooleanPresence,
    Narrative,
    Other(String),
}

/// Claim status — evidentiary record description, not objective truth.
///
/// | Status | Meaning |
/// |---|---|
/// | `reported` | Asserted by at least one source; not yet assessed against others |
/// | `supported` | One or more supporting evidence refs recorded (not "proven true") |
/// | `disputed` | Supporting and disputing evidence both present |
/// | `unresolved` | Insufficient comparable evidence to support or dispute |
/// | `retracted` | Originator or curator withdrew the claim |
/// | `superseded` | A later claim replaces this one; original retained |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaimStatus {
    Reported,
    Supported,
    Disputed,
    Unresolved,
    Retracted,
    Superseded,
}

/// Typed claim value — comparisons must not depend on undocumented NL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ClaimValue {
    Text {
        value: String,
    },
    Categorical {
        value: String,
        /// When true, distinct categories for the same subject/context conflict.
        exclusive: bool,
    },
    Number {
        value: f64,
        units: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uncertainty_absolute: Option<f64>,
    },
    Boolean {
        value: bool,
        /// Scope description required for presence/absence comparisons.
        scope: String,
    },
    Temporal {
        qualifier: TemporalQualifier,
    },
    Spatial {
        qualifier: LocationQualifier,
    },
    Unknown {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
}

/// Provenance of how the claim was formed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimProvenance {
    pub epistemic_class: EpistemicClass,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// Versioned structured claim.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Claim {
    pub schema_version: String,
    pub claim_id: ClaimId,
    pub subject: String,
    pub claim_type: ClaimType,
    pub value: ClaimValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default)]
    pub time_qualifier: FieldPresence<TemporalQualifier>,
    #[serde(default)]
    pub location_qualifier: FieldPresence<LocationQualifier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supporting_evidence: Vec<EvidenceId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disputing_evidence: Vec<EvidenceId>,
    pub provenance: ClaimProvenance,
    pub status: ClaimStatus,
    /// Structured measurement conditions for comparison (not freeform prose).
    /// Compared by exact string equality when both sides present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measurement_conditions: Option<String>,
    /// Freeform context; must not be used for structured conflict comparison.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freeform_notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<ClaimId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl Claim {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != CLAIM_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "claim '{}': unsupported schema_version '{}'; expected '{}'",
                self.claim_id, self.schema_version, CLAIM_SCHEMA_VERSION
            )));
        }
        if self.claim_id.trim().is_empty() {
            return Err(NullwakeError::Validation("empty claim_id".into()));
        }
        if self.subject.trim().is_empty() {
            return Err(NullwakeError::Validation(format!(
                "claim '{}': empty subject",
                self.claim_id
            )));
        }
        if let ClaimValue::Number {
            units,
            uncertainty_absolute,
            ..
        } = &self.value
        {
            if units.trim().is_empty() {
                return Err(NullwakeError::Validation(format!(
                    "claim '{}': number value requires units",
                    self.claim_id
                )));
            }
            if let Some(u) = uncertainty_absolute {
                if !u.is_finite() || *u < 0.0 {
                    return Err(NullwakeError::Validation(format!(
                        "claim '{}': invalid uncertainty",
                        self.claim_id
                    )));
                }
            }
        }
        if let ClaimValue::Boolean { scope, .. } = &self.value {
            if scope.trim().is_empty() {
                return Err(NullwakeError::Validation(format!(
                    "claim '{}': boolean presence claim requires non-empty scope",
                    self.claim_id
                )));
            }
        }
        if let Some(t) = self.time_qualifier.as_known() {
            t.validate()?;
        }
        if let Some(l) = self.location_qualifier.as_known() {
            l.validate()?;
        }
        if let ClaimValue::Temporal { qualifier } = &self.value {
            qualifier.validate()?;
        }
        if let ClaimValue::Spatial { qualifier } = &self.value {
            qualifier.validate()?;
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut stripped = self.clone();
        stripped.digest = None;
        hash_json(&stripped)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.validate()?;
        self.digest = Some(self.compute_digest()?);
        Ok(self)
    }

    /// Same subject + compatible context for conflict comparison.
    pub fn same_comparison_key(&self, other: &Self) -> bool {
        self.subject == other.subject && self.context == other.context
    }
}
