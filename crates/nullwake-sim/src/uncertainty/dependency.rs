//! Statistical and provenance dependency declarations.
//!
//! Shared provenance ≠ correlation coefficient.
//! Distinct evidence ≠ statistical independence.
//! Default when insufficient: unknown — never independent.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

pub const DEPENDENCY_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyKind {
    /// Overlapping evidence / assumptions — not a numeric correlation.
    ProvenanceDependency,
    /// Declared mathematical joint relationship.
    StatisticalDependency,
    /// One quantity derived from another via a specified transform.
    DeterministicDependency,
    /// Relationship not established.
    UnknownDependency,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "relation")]
pub enum StatisticalRelation {
    ExplicitIndependence,
    UnknownDependence,
    PerfectPositiveCorrelation,
    PerfectNegativeCorrelation,
    CorrelationCoefficient {
        rho: f64,
        /// Family assumptions needed to interpret ρ (e.g. "joint_normal_pair").
        interpretation_assumptions: String,
    },
    DeterministicAffine {
        /// y = a*x + b
        a: f64,
        b: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DependencyDeclaration {
    pub schema_version: String,
    pub dependency_id: String,
    pub quantity_a: String,
    pub quantity_b: String,
    pub kind: DependencyKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statistical: Option<StatisticalRelation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared_evidence_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl DependencyDeclaration {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != DEPENDENCY_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported dependency schema '{}'",
                self.schema_version
            )));
        }
        if self.dependency_id.trim().is_empty()
            || self.quantity_a.trim().is_empty()
            || self.quantity_b.trim().is_empty()
        {
            return Err(NullwakeError::Validation(
                "dependency_id and quantity ids required".into(),
            ));
        }
        if self.quantity_a == self.quantity_b {
            return Err(NullwakeError::Validation(
                "dependency quantities must differ".into(),
            ));
        }
        match self.kind {
            DependencyKind::ProvenanceDependency => {
                if self.shared_evidence_refs.is_empty() && self.notes.is_none() {
                    return Err(NullwakeError::Validation(
                        "provenance dependency requires shared_evidence_refs or notes".into(),
                    ));
                }
                // Must not invent a correlation from provenance alone
                if let Some(StatisticalRelation::CorrelationCoefficient { .. }) = self.statistical {
                    return Err(NullwakeError::Validation(
                        "provenance dependency must not carry an invented correlation coefficient; \
                         declare StatisticalDependency separately if modeled"
                            .into(),
                    ));
                }
            }
            DependencyKind::StatisticalDependency => {
                let Some(rel) = &self.statistical else {
                    return Err(NullwakeError::Validation(
                        "statistical dependency requires statistical relation".into(),
                    ));
                };
                match rel {
                    StatisticalRelation::CorrelationCoefficient {
                        rho,
                        interpretation_assumptions,
                    } => {
                        if !rho.is_finite() || !(-1.0..=1.0).contains(rho) {
                            return Err(NullwakeError::Validation(
                                "correlation coefficient must be finite in [-1,1]".into(),
                            ));
                        }
                        if interpretation_assumptions.trim().is_empty() {
                            return Err(NullwakeError::Validation(
                                "correlation requires interpretation_assumptions \
                                 (a correlation matrix does not fully specify a joint \
                                 for arbitrary marginals)"
                                    .into(),
                            ));
                        }
                    }
                    StatisticalRelation::DeterministicAffine { a, b } => {
                        if !a.is_finite() || !b.is_finite() {
                            return Err(NullwakeError::Validation(
                                "affine coefficients must be finite".into(),
                            ));
                        }
                    }
                    StatisticalRelation::ExplicitIndependence
                    | StatisticalRelation::UnknownDependence
                    | StatisticalRelation::PerfectPositiveCorrelation
                    | StatisticalRelation::PerfectNegativeCorrelation => {}
                }
            }
            DependencyKind::DeterministicDependency => match &self.statistical {
                Some(StatisticalRelation::DeterministicAffine { a, b }) => {
                    if !a.is_finite() || !b.is_finite() {
                        return Err(NullwakeError::Validation(
                            "affine coefficients must be finite".into(),
                        ));
                    }
                }
                _ => {
                    return Err(NullwakeError::Validation(
                        "deterministic dependency requires DeterministicAffine relation".into(),
                    ));
                }
            },
            DependencyKind::UnknownDependency => {
                if matches!(
                    self.statistical,
                    Some(StatisticalRelation::ExplicitIndependence)
                ) {
                    return Err(NullwakeError::Validation(
                        "unknown dependency cannot declare explicit independence".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.validate()?;
        let mut stripped = self.clone();
        stripped.digest = None;
        self.digest = Some(hash_json(&stripped)?);
        Ok(self)
    }
}

/// Pairwise correlation matrix validation (optional advanced path).
pub fn validate_correlation_matrix(matrix: &[Vec<f64>], tol: f64) -> Result<()> {
    let n = matrix.len();
    if n == 0 {
        return Err(NullwakeError::Validation("empty correlation matrix".into()));
    }
    for (i, row) in matrix.iter().enumerate() {
        if row.len() != n {
            return Err(NullwakeError::Validation(
                "correlation matrix must be square".into(),
            ));
        }
        for (j, &v) in row.iter().enumerate() {
            if !v.is_finite() || !(-1.0..=1.0).contains(&v) {
                return Err(NullwakeError::Validation(format!(
                    "invalid correlation at ({i},{j})"
                )));
            }
            if (matrix[j][i] - v).abs() > tol {
                return Err(NullwakeError::Validation(
                    "correlation matrix must be symmetric".into(),
                ));
            }
        }
        if (matrix[i][i] - 1.0).abs() > tol {
            return Err(NullwakeError::Validation(
                "correlation matrix diagonal must be 1".into(),
            ));
        }
    }
    // Sylvester criterion for 2x2 / simple eigenvalue check via leading minors for small n
    if !is_positive_semidefinite(matrix, tol) {
        return Err(NullwakeError::Validation(
            "correlation matrix is not positive semidefinite within tolerance".into(),
        ));
    }
    Ok(())
}

fn is_positive_semidefinite(m: &[Vec<f64>], tol: f64) -> bool {
    let n = m.len();
    // Cholesky with tolerance
    let mut a = m.to_vec();
    for i in 0..n {
        for j in 0..=i {
            let mut sum = a[i][j];
            for k in 0..j {
                sum -= a[i][k] * a[j][k];
            }
            if i == j {
                if sum < -tol {
                    return false;
                }
                a[i][j] = sum.max(0.0).sqrt();
            } else {
                if a[j][j].abs() < tol {
                    if sum.abs() > tol {
                        return false;
                    }
                    a[i][j] = 0.0;
                } else {
                    a[i][j] = sum / a[j][j];
                }
            }
        }
    }
    true
}
