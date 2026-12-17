//! Narrow deterministic transformations of uncertain quantities.
//!
//! Unknown covariance must not silently be treated as zero.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};

use super::dependency::{DependencyDeclaration, DependencyKind, StatisticalRelation};
use super::distribution::{DistributionSpec, NormalDist, UniformDist};
use super::interval::{BoundedInterval, IntervalOpResult};
use super::model::{UncertaintyModel, UncertaintyRepresentation};
use super::quantity::QuantityUnit;

pub const TRANSFORM_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AffineTransform {
    pub schema_version: String,
    pub a: f64,
    pub b: f64,
    pub input_quantity: String,
    pub output_quantity: String,
    pub output_units: QuantityUnit,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "op")]
pub enum DerivedQuantityRequest {
    Affine(AffineTransform),
    UnitConversion {
        input_quantity: String,
        target_units: QuantityUnit,
    },
    Difference {
        left_quantity: String,
        right_quantity: String,
        output_quantity: String,
    },
    Sum {
        left_quantity: String,
        right_quantity: String,
        output_quantity: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransformResult {
    Interval(BoundedInterval),
    Distribution(DistributionSpec),
    Unsupported { reason: String },
    InsufficientDependencyInformation { reason: String },
}

pub fn apply_affine_to_interval(
    interval: &BoundedInterval,
    a: f64,
    b: f64,
) -> Result<BoundedInterval> {
    let scaled = interval.scale(a)?;
    scaled.translate(b)
}

pub fn apply_affine_to_normal(n: &NormalDist, a: f64, b: f64) -> Result<NormalDist> {
    // Y = aX + b ⇒ Normal(aμ+b, |a|σ)
    NormalDist::new(a * n.mean + b, a.abs() * n.std_dev, n.units.clone())
}

pub fn apply_affine_to_uniform(u: &UniformDist, a: f64, b: f64) -> Result<UniformDist> {
    let lo = a * u.lower + b;
    let hi = a * u.upper + b;
    if a >= 0.0 {
        UniformDist::new(lo, hi, u.units.clone())
    } else {
        UniformDist::new(hi, lo, u.units.clone())
    }
}

/// Variance of sum X+Y requires dependency information.
/// Returns a numeric variance description without inventing a full joint family.
pub fn variance_of_sum(
    var_x: f64,
    var_y: f64,
    dep: Option<&DependencyDeclaration>,
) -> TransformResult {
    match dep.map(|d| (&d.kind, d.statistical.as_ref())) {
        Some((
            DependencyKind::StatisticalDependency,
            Some(StatisticalRelation::ExplicitIndependence),
        )) => {
            let v = var_x + var_y;
            TransformResult::Unsupported {
                reason: format!(
                    "variance_of_sum under independence = {v}; full joint distribution not constructed"
                ),
            }
        }
        Some((
            DependencyKind::StatisticalDependency,
            Some(StatisticalRelation::PerfectPositiveCorrelation),
        )) => {
            let v = (var_x.sqrt() + var_y.sqrt()).powi(2);
            TransformResult::Unsupported {
                reason: format!(
                    "variance_of_sum under perfect positive correlation = {v}; joint dist not constructed"
                ),
            }
        }
        Some((
            DependencyKind::StatisticalDependency,
            Some(StatisticalRelation::CorrelationCoefficient { rho, .. }),
        )) => {
            let v = var_x + var_y + 2.0 * rho * var_x.sqrt() * var_y.sqrt();
            TransformResult::Unsupported {
                reason: format!(
                    "variance_of_sum with rho={rho} = {v}; joint dist not constructed from correlation alone"
                ),
            }
        }
        Some((DependencyKind::UnknownDependency, _)) | None => {
            TransformResult::InsufficientDependencyInformation {
                reason: "variance of sum requires explicit dependence model; \
                         unknown covariance is not treated as zero"
                    .into(),
            }
        }
        _ => TransformResult::InsufficientDependencyInformation {
            reason: "insufficient or unsupported dependency for variance of sum".into(),
        },
    }
}

pub fn derive_from_models(
    request: &DerivedQuantityRequest,
    models: &std::collections::BTreeMap<String, UncertaintyModel>,
    deps: &[DependencyDeclaration],
) -> Result<TransformResult> {
    match request {
        DerivedQuantityRequest::Affine(aff) => {
            let model = models
                .values()
                .find(|x| x.quantity_id == aff.input_quantity)
                .ok_or_else(|| {
                    NullwakeError::Validation(format!(
                        "unknown input quantity '{}'",
                        aff.input_quantity
                    ))
                })?;
            match &model.representation {
                UncertaintyRepresentation::BoundedInterval { interval } => {
                    let out = apply_affine_to_interval(interval, aff.a, aff.b)?;
                    let mut converted = out;
                    if converted.units.kind != aff.output_units.kind {
                        converted = converted.convert_units(&aff.output_units)?;
                    } else {
                        converted.units = aff.output_units.clone();
                        converted.digest = Some(converted.compute_digest()?);
                    }
                    Ok(TransformResult::Interval(converted))
                }
                UncertaintyRepresentation::ProbabilityDistribution {
                    distribution: DistributionSpec::Normal(n),
                } => {
                    let out = apply_affine_to_normal(n, aff.a, aff.b)?;
                    Ok(TransformResult::Distribution(DistributionSpec::Normal(out)))
                }
                UncertaintyRepresentation::ProbabilityDistribution {
                    distribution: DistributionSpec::Uniform(u),
                } => {
                    let out = apply_affine_to_uniform(u, aff.a, aff.b)?;
                    Ok(TransformResult::Distribution(DistributionSpec::Uniform(
                        out,
                    )))
                }
                UncertaintyRepresentation::Unknown { .. } => {
                    Ok(TransformResult::InsufficientDependencyInformation {
                        reason: "cannot transform Unknown".into(),
                    })
                }
                _ => Ok(TransformResult::Unsupported {
                    reason: "affine transform not supported for this representation".into(),
                }),
            }
        }
        DerivedQuantityRequest::UnitConversion {
            input_quantity,
            target_units,
        } => {
            let model = models
                .values()
                .find(|x| x.quantity_id == *input_quantity)
                .ok_or_else(|| {
                    NullwakeError::Validation(format!("unknown quantity '{input_quantity}'"))
                })?;
            match &model.representation {
                UncertaintyRepresentation::BoundedInterval { interval } => Ok(
                    TransformResult::Interval(interval.convert_units(target_units)?),
                ),
                _ => Ok(TransformResult::Unsupported {
                    reason: "unit conversion currently supported for intervals".into(),
                }),
            }
        }
        DerivedQuantityRequest::Difference {
            left_quantity,
            right_quantity,
            ..
        }
        | DerivedQuantityRequest::Sum {
            left_quantity,
            right_quantity,
            ..
        } => {
            let left = models.values().find(|x| x.quantity_id == *left_quantity);
            let right = models.values().find(|x| x.quantity_id == *right_quantity);
            let (Some(l), Some(r)) = (left, right) else {
                return Ok(TransformResult::InsufficientDependencyInformation {
                    reason: "missing input models".into(),
                });
            };
            let dep = deps.iter().find(|d| {
                (d.quantity_a == *left_quantity && d.quantity_b == *right_quantity)
                    || (d.quantity_a == *right_quantity && d.quantity_b == *left_quantity)
            });

            // Interval difference/sum under unknown dependence: interval arithmetic is
            // valid for bounds but may be conservative; require dep note for probability.
            if let (
                UncertaintyRepresentation::BoundedInterval { interval: li },
                UncertaintyRepresentation::BoundedInterval { interval: ri },
            ) = (&l.representation, &r.representation)
            {
                li.units.require_compatible(&ri.units)?;
                let (lo, hi) = if matches!(request, DerivedQuantityRequest::Sum { .. }) {
                    (li.lower + ri.lower, li.upper + ri.upper)
                } else {
                    (li.lower - ri.upper, li.upper - ri.lower)
                };
                let out = BoundedInterval::closed(lo, hi, li.units.clone())?;
                return Ok(TransformResult::Interval(out));
            }

            // Probability variance path
            let var_l = match &l.representation {
                UncertaintyRepresentation::ProbabilityDistribution { distribution } => {
                    distribution.variance()?
                }
                _ => {
                    return Ok(TransformResult::Unsupported {
                        reason: "sum/difference variance requires probability models".into(),
                    });
                }
            };
            let var_r = match &r.representation {
                UncertaintyRepresentation::ProbabilityDistribution { distribution } => {
                    distribution.variance()?
                }
                _ => {
                    return Ok(TransformResult::Unsupported {
                        reason: "sum/difference variance requires probability models".into(),
                    });
                }
            };
            Ok(variance_of_sum(var_l, var_r, dep))
        }
    }
}

/// Convenience: interval intersection result as Option.
pub fn interval_or_empty(r: IntervalOpResult) -> Option<BoundedInterval> {
    match r {
        IntervalOpResult::Interval(i) => Some(i),
        IntervalOpResult::Empty { .. } => None,
    }
}
