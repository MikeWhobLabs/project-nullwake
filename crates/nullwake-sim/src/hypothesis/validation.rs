//! Hypothesis catalog validation.

use serde::{Deserialize, Serialize};

use crate::error::Result;

use super::hypothesis_catalog::HypothesisCatalog;
use super::hypothesis_def::MechanismExecutability;
use super::prediction::PredictionLockKind;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HypothesisValidationReport {
    pub ok: bool,
    #[serde(default)]
    pub errors: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub hypothesis_count: usize,
    pub prediction_set_count: usize,
}

pub fn validate_hypothesis_catalog(
    catalog: &HypothesisCatalog,
) -> Result<HypothesisValidationReport> {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    for h in catalog.hypotheses.values() {
        if let Err(e) = h.validate() {
            errors.push(format!("hypothesis {}: {e}", h.hypothesis_id));
        }
        for psid in &h.prediction_set_ids {
            if !catalog.prediction_sets.contains_key(psid) {
                errors.push(format!(
                    "hypothesis {} references missing prediction set {}",
                    h.hypothesis_id, psid
                ));
            }
        }
        if matches!(
            h.mechanism_executability,
            MechanismExecutability::Unsupported { .. }
                | MechanismExecutability::AuthoredOnly { .. }
        ) {
            for psid in &h.prediction_set_ids {
                if let Some(set) = catalog.prediction_sets.get(psid) {
                    for p in set.predictions.values() {
                        if p.is_simulator_derived() {
                            errors.push(format!(
                                "prediction {} claims simulator_derived but hypothesis {} mechanism is not engine-executable",
                                p.prediction_id, h.hypothesis_id
                            ));
                        }
                    }
                }
            }
        }
    }

    for set in catalog.prediction_sets.values() {
        if let Err(e) = set.validate() {
            errors.push(format!("prediction_set {}: {e}", set.prediction_set_id));
        }
        if set.locked && matches!(set.lock_kind, PredictionLockKind::ProspectiveLocked) {
            for p in set.predictions.values() {
                if matches!(
                    p.lock_kind,
                    PredictionLockKind::Retrospective | PredictionLockKind::RevisedPostHoc
                ) {
                    errors.push(format!(
                        "set {} prospectively locked but prediction {} is {:?}",
                        set.prediction_set_id, p.prediction_id, p.lock_kind
                    ));
                }
            }
        }
        if let Some(prev) = &set.revises_set {
            if !catalog.prediction_sets.contains_key(prev)
                && !catalog.hypotheses.values().any(|h| {
                    // original may live outside catalog — warn only
                    let _ = h;
                    false
                })
            {
                warnings.push(format!(
                    "revised set {} references prior set {} not in this catalog",
                    set.prediction_set_id, prev
                ));
            }
        }
    }

    Ok(HypothesisValidationReport {
        ok: errors.is_empty(),
        errors,
        warnings,
        hypothesis_count: catalog.hypotheses.len(),
        prediction_set_count: catalog.prediction_sets.len(),
    })
}
