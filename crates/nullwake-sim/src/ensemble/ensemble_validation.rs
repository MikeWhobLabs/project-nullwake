//! Ensemble specification validation.

use serde::{Deserialize, Serialize};

use crate::config::ExperimentConfig;
use crate::error::{NullwakeError, Result};
use crate::uncertainty::UncertaintyCatalog;

use super::parameter_binding::{default_parameter_registry, ReviewedBindingRegistry};
use super::scenario_design::EnsembleSpec;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnsembleValidationReport {
    pub ok: bool,
    pub issues: Vec<String>,
}

pub fn validate_ensemble_spec(
    spec: &EnsembleSpec,
    base: &ExperimentConfig,
    bindings: &ReviewedBindingRegistry,
    unc: &UncertaintyCatalog,
) -> Result<EnsembleValidationReport> {
    let mut issues = Vec::new();
    base.validate()
        .map_err(|e| NullwakeError::Validation(format!("base config invalid: {e}")))?;

    let unc_dig = unc.compute_digest()?;
    if unc_dig != spec.uncertainty_catalog_digest {
        issues.push(format!(
            "uncertainty catalog digest mismatch: spec={} actual={unc_dig}",
            spec.uncertainty_catalog_digest
        ));
    }
    let bind_dig = bindings.compute_digest()?;
    if bind_dig != spec.binding_registry_digest {
        issues.push(format!(
            "binding registry digest mismatch: spec={} actual={bind_dig}",
            spec.binding_registry_digest
        ));
    }

    let registry = default_parameter_registry();
    for id in &spec.binding_ids {
        match bindings.bindings.get(id) {
            None => issues.push(format!("missing binding '{id}'")),
            Some(b) => {
                if let Err(e) = b.validate_against(&registry, unc) {
                    issues.push(format!("binding '{id}': {e}"));
                }
            }
        }
    }
    for gid in &spec.binding_group_ids {
        if !bindings.groups.contains_key(gid) {
            issues.push(format!("missing binding group '{gid}'"));
        }
    }
    if spec.experimental_question.trim().is_empty() {
        issues.push("experimental_question required".into());
    }

    Ok(EnsembleValidationReport {
        ok: issues.is_empty(),
        issues,
    })
}
