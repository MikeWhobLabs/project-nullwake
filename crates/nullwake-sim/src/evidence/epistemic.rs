//! Epistemic classifications for evidence and claims.
//!
//! Categories are not always mutually exclusive in real-world situations.
//! A measurement is an observation with a measurement process and uncertainty.
//! An eyewitness account is evidence that a person made a report — not
//! automatically evidence that the reported event occurred exactly as described.
//!
//! Categories are **labels**, not credibility scores and not a total order of truthfulness.
//! Measurements are not automatically more truthful than witness reports.
//! Derived conclusions are not automatically stronger than their sources.
//!
//! **Promotion rule:** no transformation may silently reclassify into a forbidden
//! target without an explicit, reviewable operation and non-empty justification.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};

/// Epistemic classification of an evidence record or claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpistemicClass {
    /// Direct recorded observation by the documenting agent/instrument.
    DirectRecordedObservation,
    /// Reported secondhand information (someone said X occurred).
    ReportedSecondhand,
    /// Measurement with an explicit measurement process.
    Measurement,
    /// Derived calculation from stated inputs and method.
    DerivedCalculation,
    /// Explicitly attributed analytical conclusion.
    Interpretation,
    /// Hypothetical assumption under consideration — not established.
    HypotheticalAssumption,
    /// Explicitly unknown.
    Unknown,
}

impl EpistemicClass {
    /// Transitions that must not occur silently.
    ///
    /// This is an explicit denylist of reclassifications that would erase a weaker
    /// or more tentative epistemic character. It is **not** a universal hierarchy:
    /// `Measurement` is not ranked above `ReportedSecondhand`, and
    /// `DerivedCalculation` is not ranked above its sources.
    pub fn requires_reviewed_transition(from: Self, to: Self) -> bool {
        if from == to {
            return false;
        }
        matches!(
            (from, to),
            // Hypothesis must not become established observation-like classes
            (
                Self::HypotheticalAssumption,
                Self::DirectRecordedObservation
                    | Self::Measurement
                    | Self::ReportedSecondhand
                    | Self::DerivedCalculation
                    | Self::Interpretation
            )
            // Reports must not become direct observations or measurements
            | (
                Self::ReportedSecondhand,
                Self::DirectRecordedObservation | Self::Measurement
            )
            // Interpretation / derived must not become direct observations or measurements
            | (
                Self::Interpretation | Self::DerivedCalculation,
                Self::DirectRecordedObservation | Self::Measurement
            )
            // Unknown must not silently become any positive class
            | (
                Self::Unknown,
                Self::DirectRecordedObservation
                    | Self::Measurement
                    | Self::ReportedSecondhand
                    | Self::DerivedCalculation
                    | Self::Interpretation
                    | Self::HypotheticalAssumption
            )
        )
    }

    /// True when `from → to` is a forbidden silent reclassification
    /// (no reviewed justification supplied).
    pub fn is_forbidden_silent_reclassification(from: Self, to: Self) -> bool {
        Self::requires_reviewed_transition(from, to)
    }

    /// Validate an explicit reclassification. Same-class is always ok.
    /// Lateral moves not on the denylist are allowed without justification.
    /// Denied transitions require non-empty justification.
    pub fn validate_transition(from: Self, to: Self, justification: Option<&str>) -> Result<()> {
        if from == to {
            return Ok(());
        }
        if !Self::requires_reviewed_transition(from, to) {
            return Ok(());
        }
        match justification.map(str::trim).filter(|s| !s.is_empty()) {
            Some(_) => Ok(()),
            None => Err(NullwakeError::Validation(format!(
                "epistemic reclassification {:?} → {:?} requires explicit non-empty justification; \
                 categories are labels not a truthfulness ranking",
                from, to
            ))),
        }
    }
}

/// Explicit, reviewable epistemic reclassification (append-only audit record).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpistemicTransition {
    pub from: EpistemicClass,
    pub to: EpistemicClass,
    pub justification: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_at: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supporting_evidence: Vec<String>,
}

impl EpistemicTransition {
    pub fn validate(&self) -> Result<()> {
        if self.justification.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "EpistemicTransition.justification must be non-empty".into(),
            ));
        }
        EpistemicClass::validate_transition(self.from, self.to, Some(&self.justification))
    }
}

/// Optional note explaining multi-class or boundary cases.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpistemicNote {
    pub primary: EpistemicClass,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<EpistemicClass>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justification: Option<String>,
    /// When present, records an explicit reviewed reclassification into `primary`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<EpistemicTransition>,
}

impl EpistemicNote {
    pub fn primary(primary: EpistemicClass) -> Self {
        Self {
            primary,
            also: Vec::new(),
            justification: None,
            transition: None,
        }
    }
}
