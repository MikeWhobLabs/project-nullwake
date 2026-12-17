//! Versioned uncertainty models with assumption provenance.
//!
//! Evidence may establish an interval; a researcher may later select a distribution.
//! Those are separate records — the second must not overwrite the first.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

use super::classification::UncertaintyKind;
use super::distribution::DistributionSpec;
use super::interval::BoundedInterval;
use super::quantity::QuantityUnit;

pub const MODEL_SCHEMA_VERSION: &str = "1.0.0";

pub type ModelId = String;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum UncertaintyRepresentation {
    /// No justified numerical value or range.
    Unknown {
        reason: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        classification_note: Option<String>,
    },
    /// Possibility range without implied distribution.
    BoundedInterval { interval: BoundedInterval },
    /// Explicit probability model.
    ProbabilityDistribution { distribution: DistributionSpec },
    /// Unweighted categorical/numeric alternatives (no equal-probability assumption).
    UnweightedAlternatives {
        alternatives: DiscreteAlternativeSet,
    },
    /// Explicitly weighted discrete outcomes.
    WeightedAlternatives { distribution: DistributionSpec },
    /// Named alternative model assumptions without ranking/averaging.
    ModelAlternatives { alternatives: Vec<ModelAlternative> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscreteAlternativeSet {
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numeric_values: Option<Vec<f64>>,
    pub units: QuantityUnit,
}

impl DiscreteAlternativeSet {
    pub fn validate(&self) -> Result<()> {
        if self.labels.is_empty() {
            return Err(NullwakeError::Validation(
                "unweighted alternatives require ≥1 label".into(),
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for l in &self.labels {
            if !seen.insert(l.clone()) {
                return Err(NullwakeError::Validation(format!(
                    "duplicate alternative label '{l}'"
                )));
            }
        }
        if let Some(vals) = &self.numeric_values {
            if vals.len() != self.labels.len() {
                return Err(NullwakeError::Validation(
                    "numeric_values length must match labels".into(),
                ));
            }
            for v in vals {
                if !v.is_finite() {
                    return Err(NullwakeError::Validation(
                        "nonfinite alternative value".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelAlternative {
    pub name: String,
    pub model_id: ModelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// Full uncertainty model record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UncertaintyModel {
    pub schema_version: String,
    pub model_id: ModelId,
    pub quantity_id: String,
    pub uncertainty_kind: UncertaintyKind,
    pub representation: UncertaintyRepresentation,
    pub units: QuantityUnit,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assumption_justification: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub originator: Option<String>,
    #[serde(default)]
    pub hypothetical: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revises: Option<ModelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl UncertaintyModel {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != MODEL_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported model schema '{}'",
                self.schema_version
            )));
        }
        if self.model_id.trim().is_empty() || self.quantity_id.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "model_id and quantity_id required".into(),
            ));
        }
        match &self.representation {
            UncertaintyRepresentation::Unknown { reason, .. } => {
                if reason.trim().is_empty() {
                    return Err(NullwakeError::Validation(
                        "Unknown representation requires a reason".into(),
                    ));
                }
            }
            UncertaintyRepresentation::BoundedInterval { interval } => {
                interval.validate()?;
                self.units.require_compatible(&interval.units)?;
            }
            UncertaintyRepresentation::ProbabilityDistribution { distribution }
            | UncertaintyRepresentation::WeightedAlternatives { distribution } => {
                distribution.validate()?;
                self.units.require_compatible(distribution.units())?;
                if self
                    .assumption_justification
                    .as_ref()
                    .map(|s| s.trim().is_empty())
                    != Some(false)
                {
                    return Err(NullwakeError::Validation(
                        "probability model requires non-empty assumption_justification".into(),
                    ));
                }
            }
            UncertaintyRepresentation::UnweightedAlternatives { alternatives } => {
                alternatives.validate()?;
                self.units.require_compatible(&alternatives.units)?;
            }
            UncertaintyRepresentation::ModelAlternatives { alternatives } => {
                if alternatives.is_empty() {
                    return Err(NullwakeError::Validation(
                        "model alternatives require ≥1 entry".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut s = self.clone();
        s.digest = None;
        hash_json(&s)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.validate()?;
        self.digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn is_sampling_eligible(&self) -> bool {
        matches!(
            self.representation,
            UncertaintyRepresentation::ProbabilityDistribution { .. }
                | UncertaintyRepresentation::WeightedAlternatives { .. }
        )
    }
}
