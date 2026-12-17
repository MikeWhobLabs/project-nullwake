//! Physical and logical admissibility constraints.
//!
//! Never silently truncate or condition probability distributions.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

use super::distribution::DistributionSpec;
use super::interval::BoundedInterval;
use super::model::{UncertaintyModel, UncertaintyRepresentation};

pub const CONSTRAINT_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ConstraintKind {
    LowerBound {
        quantity_id: String,
        bound: f64,
    },
    UpperBound {
        quantity_id: String,
        bound: f64,
    },
    Positive {
        quantity_id: String,
    },
    NonNegative {
        quantity_id: String,
    },
    CrossInequality {
        left_quantity: String,
        right_quantity: String,
        /// left ≤ right when `lte`, else left < right conceptually for documentation;
        /// evaluation uses ≤ for closed ranges.
        le: bool,
    },
    Equality {
        quantity_a: String,
        quantity_b: String,
    },
    MutuallyExclusive {
        quantity_id: String,
        categories: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdmissibilityConstraint {
    pub schema_version: String,
    pub constraint_id: String,
    pub definition: ConstraintKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintEval {
    Satisfied,
    Violated,
    InsufficientInformation,
    NotEvaluable,
    /// Range admits both satisfying and violating values.
    PartiallySatisfiable,
    /// Distribution places probability outside physical constraint — modeling conflict.
    DistributionSupportConflict {
        explanation: String,
    },
}

impl AdmissibilityConstraint {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != CONSTRAINT_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported constraint schema '{}'",
                self.schema_version
            )));
        }
        if self.constraint_id.trim().is_empty() {
            return Err(NullwakeError::Validation("empty constraint_id".into()));
        }
        Ok(())
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.validate()?;
        let mut s = self.clone();
        s.digest = None;
        self.digest = Some(hash_json(&s)?);
        Ok(self)
    }

    pub fn evaluate_assignment(
        &self,
        assignments: &std::collections::BTreeMap<String, f64>,
    ) -> ConstraintEval {
        match &self.definition {
            ConstraintKind::LowerBound { quantity_id, bound } => {
                match assignments.get(quantity_id) {
                    Some(v) if v.is_finite() => {
                        if *v >= *bound {
                            ConstraintEval::Satisfied
                        } else {
                            ConstraintEval::Violated
                        }
                    }
                    _ => ConstraintEval::InsufficientInformation,
                }
            }
            ConstraintKind::UpperBound { quantity_id, bound } => {
                match assignments.get(quantity_id) {
                    Some(v) if v.is_finite() => {
                        if *v <= *bound {
                            ConstraintEval::Satisfied
                        } else {
                            ConstraintEval::Violated
                        }
                    }
                    _ => ConstraintEval::InsufficientInformation,
                }
            }
            ConstraintKind::Positive { quantity_id } => match assignments.get(quantity_id) {
                Some(v) if v.is_finite() => {
                    if *v > 0.0 {
                        ConstraintEval::Satisfied
                    } else {
                        ConstraintEval::Violated
                    }
                }
                _ => ConstraintEval::InsufficientInformation,
            },
            ConstraintKind::NonNegative { quantity_id } => match assignments.get(quantity_id) {
                Some(v) if v.is_finite() => {
                    if *v >= 0.0 {
                        ConstraintEval::Satisfied
                    } else {
                        ConstraintEval::Violated
                    }
                }
                _ => ConstraintEval::InsufficientInformation,
            },
            ConstraintKind::CrossInequality {
                left_quantity,
                right_quantity,
                ..
            } => match (
                assignments.get(left_quantity),
                assignments.get(right_quantity),
            ) {
                (Some(l), Some(r)) if l.is_finite() && r.is_finite() => {
                    if l <= r {
                        ConstraintEval::Satisfied
                    } else {
                        ConstraintEval::Violated
                    }
                }
                _ => ConstraintEval::InsufficientInformation,
            },
            ConstraintKind::Equality {
                quantity_a,
                quantity_b,
            } => match (assignments.get(quantity_a), assignments.get(quantity_b)) {
                (Some(a), Some(b)) if a.is_finite() && b.is_finite() => {
                    if (a - b).abs() <= 1e-12 {
                        ConstraintEval::Satisfied
                    } else {
                        ConstraintEval::Violated
                    }
                }
                _ => ConstraintEval::InsufficientInformation,
            },
            ConstraintKind::MutuallyExclusive { .. } => ConstraintEval::NotEvaluable,
        }
    }

    /// Evaluate against an uncertain model (interval / distribution support).
    pub fn evaluate_model(&self, model: &UncertaintyModel) -> ConstraintEval {
        let qid = match &self.definition {
            ConstraintKind::LowerBound { quantity_id, .. }
            | ConstraintKind::UpperBound { quantity_id, .. }
            | ConstraintKind::Positive { quantity_id }
            | ConstraintKind::NonNegative { quantity_id }
            | ConstraintKind::MutuallyExclusive { quantity_id, .. } => Some(quantity_id.as_str()),
            _ => None,
        };
        if let Some(id) = qid {
            if id != model.quantity_id {
                return ConstraintEval::NotEvaluable;
            }
        }

        match (&self.definition, &model.representation) {
            (
                ConstraintKind::LowerBound { bound, .. },
                UncertaintyRepresentation::BoundedInterval { interval },
            ) => eval_interval_lower(interval, *bound),
            (
                ConstraintKind::UpperBound { bound, .. },
                UncertaintyRepresentation::BoundedInterval { interval },
            ) => eval_interval_upper(interval, *bound),
            (
                ConstraintKind::Positive { .. },
                UncertaintyRepresentation::BoundedInterval { interval },
            ) => eval_interval_lower(interval, f64::MIN_POSITIVE),
            (
                ConstraintKind::NonNegative { .. },
                UncertaintyRepresentation::BoundedInterval { interval },
            ) => eval_interval_lower(interval, 0.0),
            (
                ConstraintKind::LowerBound { .. }
                | ConstraintKind::UpperBound { .. }
                | ConstraintKind::Positive { .. }
                | ConstraintKind::NonNegative { .. },
                UncertaintyRepresentation::ProbabilityDistribution { distribution }
                | UncertaintyRepresentation::WeightedAlternatives { distribution },
            ) => dist_constraint_conflict(self, distribution),
            (_, UncertaintyRepresentation::Unknown { .. }) => {
                ConstraintEval::InsufficientInformation
            }
            _ => ConstraintEval::NotEvaluable,
        }
    }
}

fn eval_interval_lower(interval: &BoundedInterval, bound: f64) -> ConstraintEval {
    if interval.lower >= bound {
        ConstraintEval::Satisfied
    } else if interval.upper < bound {
        ConstraintEval::Violated
    } else {
        ConstraintEval::PartiallySatisfiable
    }
}

fn eval_interval_upper(interval: &BoundedInterval, bound: f64) -> ConstraintEval {
    if interval.upper <= bound {
        ConstraintEval::Satisfied
    } else if interval.lower > bound {
        ConstraintEval::Violated
    } else {
        ConstraintEval::PartiallySatisfiable
    }
}

fn dist_constraint_conflict(
    constraint: &AdmissibilityConstraint,
    dist: &DistributionSpec,
) -> ConstraintEval {
    match dist {
        DistributionSpec::Normal(n) => {
            // Unbounded support always conflicts with any finite physical bound
            ConstraintEval::DistributionSupportConflict {
                explanation: format!(
                    "normal(mean={}, sd={}) has unbounded support; constraint {:?} \
                     is not satisfied by truncating — require explicit truncated model",
                    n.mean, n.std_dev, constraint.definition
                ),
            }
        }
        DistributionSpec::Uniform(u) => match &constraint.definition {
            ConstraintKind::LowerBound { bound, .. } => {
                if u.lower >= *bound {
                    ConstraintEval::Satisfied
                } else if u.upper < *bound {
                    ConstraintEval::Violated
                } else {
                    ConstraintEval::DistributionSupportConflict {
                        explanation: format!(
                            "uniform[{}, {}] places mass below bound {bound}; not silently clipped",
                            u.lower, u.upper
                        ),
                    }
                }
            }
            ConstraintKind::UpperBound { bound, .. } => {
                if u.upper <= *bound {
                    ConstraintEval::Satisfied
                } else if u.lower > *bound {
                    ConstraintEval::Violated
                } else {
                    ConstraintEval::DistributionSupportConflict {
                        explanation: format!(
                            "uniform[{}, {}] places mass above bound {bound}; not silently clipped",
                            u.lower, u.upper
                        ),
                    }
                }
            }
            ConstraintKind::Positive { .. } => {
                if u.lower > 0.0 {
                    ConstraintEval::Satisfied
                } else {
                    ConstraintEval::DistributionSupportConflict {
                        explanation: "uniform support includes non-positive values".into(),
                    }
                }
            }
            ConstraintKind::NonNegative { .. } => {
                if u.lower >= 0.0 {
                    ConstraintEval::Satisfied
                } else {
                    ConstraintEval::DistributionSupportConflict {
                        explanation: "uniform support includes negative values".into(),
                    }
                }
            }
            _ => ConstraintEval::NotEvaluable,
        },
        DistributionSpec::Triangular(t) => match &constraint.definition {
            ConstraintKind::NonNegative { .. } | ConstraintKind::Positive { .. } => {
                let need = matches!(constraint.definition, ConstraintKind::Positive { .. });
                if need && t.min > 0.0 || !need && t.min >= 0.0 {
                    ConstraintEval::Satisfied
                } else if t.max < 0.0 || (need && t.max <= 0.0) {
                    ConstraintEval::Violated
                } else {
                    ConstraintEval::DistributionSupportConflict {
                        explanation: "triangular support intersects forbidden region; not clipped"
                            .into(),
                    }
                }
            }
            _ => ConstraintEval::NotEvaluable,
        },
        _ => ConstraintEval::NotEvaluable,
    }
}
