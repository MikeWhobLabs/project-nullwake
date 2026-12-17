//! Structural validation for uncertainty catalogs.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};

use super::catalog::UncertaintyCatalog;
use super::catalog::UNC_CATALOG_SCHEMA_VERSION;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncIssue {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncValidationReport {
    pub ok: bool,
    pub issues: Vec<UncIssue>,
}

pub fn validate_uncertainty_catalog(cat: &UncertaintyCatalog) -> Result<UncValidationReport> {
    let mut issues = Vec::new();
    if cat.schema_version != UNC_CATALOG_SCHEMA_VERSION {
        issues.push(UncIssue {
            code: "schema".into(),
            message: format!("unsupported catalog schema {}", cat.schema_version),
        });
    }
    for (id, m) in &cat.models {
        if id != &m.model_id {
            issues.push(UncIssue {
                code: "model_key".into(),
                message: format!("map key '{id}' != model_id '{}'", m.model_id),
            });
        }
        if let Err(e) = m.validate() {
            issues.push(UncIssue {
                code: "model_invalid".into(),
                message: e.to_string(),
            });
        }
        if let Some(prev) = &m.revises {
            if !cat.models.contains_key(prev) {
                issues.push(UncIssue {
                    code: "dangling_revises".into(),
                    message: format!("model '{id}' revises missing '{prev}'"),
                });
            }
        }
        if let Some(d) = &m.digest {
            if d != &m.compute_digest()? {
                issues.push(UncIssue {
                    code: "model_digest".into(),
                    message: format!("model '{id}' digest mismatch"),
                });
            }
        }
    }
    for (id, d) in &cat.dependencies {
        if id != &d.dependency_id {
            issues.push(UncIssue {
                code: "dep_key".into(),
                message: format!("map key '{id}' != dependency_id"),
            });
        }
        if let Err(e) = d.validate() {
            issues.push(UncIssue {
                code: "dep_invalid".into(),
                message: e.to_string(),
            });
        }
    }
    for (id, c) in &cat.constraints {
        if id != &c.constraint_id {
            issues.push(UncIssue {
                code: "constraint_key".into(),
                message: format!("map key '{id}' != constraint_id"),
            });
        }
        if let Err(e) = c.validate() {
            issues.push(UncIssue {
                code: "constraint_invalid".into(),
                message: e.to_string(),
            });
        }
    }
    if let Some(d) = &cat.catalog_digest {
        if d != &cat.compute_digest()? {
            issues.push(UncIssue {
                code: "catalog_digest".into(),
                message: "catalog digest mismatch".into(),
            });
        }
    }
    issues.sort_by(|a, b| (&a.code, &a.message).cmp(&(&b.code, &b.message)));
    Ok(UncValidationReport {
        ok: issues.is_empty(),
        issues,
    })
}

pub fn validate_or_err(cat: &UncertaintyCatalog) -> Result<()> {
    let r = validate_uncertainty_catalog(cat)?;
    if r.ok {
        Ok(())
    } else {
        Err(NullwakeError::Validation(
            r.issues
                .iter()
                .map(|i| format!("{}: {}", i.code, i.message))
                .collect::<Vec<_>>()
                .join("; "),
        ))
    }
}
