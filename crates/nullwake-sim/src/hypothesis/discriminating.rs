//! Deterministic discriminating-observation analysis across prediction contracts.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::evidence::catalog::EvidenceCatalog;

use super::prediction::{ObservableKind, Prediction, PredictionPredicate, PredictionSet};

pub const DISCRIMINATING_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscriminatingStatus {
    PotentiallyDiscriminating,
    CurrentlyTestable,
    Unavailable,
    InsufficientlyModeled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscriminatingCandidate {
    pub schema_version: String,
    pub observable: ObservableKind,
    pub hypothesis_a_id: String,
    pub hypothesis_b_id: String,
    pub prediction_a_id: String,
    pub prediction_b_id: String,
    pub prediction_a_summary: String,
    pub prediction_b_summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporal_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_scope: Option<String>,
    #[serde(default)]
    pub conditions_required: Vec<String>,
    pub evidence_available: bool,
    pub evidence_comparable: bool,
    pub robust_across_declared_uncertainty: bool,
    pub status: DiscriminatingStatus,
    #[serde(default)]
    pub unsupported_assumptions: Vec<String>,
}

/// Identify observables where two hypothesis prediction sets disagree.
pub fn find_discriminating_observables(
    hyp_a_id: &str,
    set_a: &PredictionSet,
    hyp_b_id: &str,
    set_b: &PredictionSet,
    evidence: Option<&EvidenceCatalog>,
    available_evidence_ids: &[String],
) -> Vec<DiscriminatingCandidate> {
    let mut out = Vec::new();
    let observables: BTreeSet<ObservableKind> = set_a
        .predictions
        .values()
        .chain(set_b.predictions.values())
        .map(|p| p.observable)
        .collect();

    for obs in observables {
        let preds_a: Vec<&Prediction> = set_a
            .predictions
            .values()
            .filter(|p| p.observable == obs)
            .collect();
        let preds_b: Vec<&Prediction> = set_b
            .predictions
            .values()
            .filter(|p| p.observable == obs)
            .collect();
        if preds_a.is_empty() || preds_b.is_empty() {
            continue;
        }
        for pa in &preds_a {
            for pb in &preds_b {
                if predicates_equivalent(&pa.predicate, &pb.predicate)
                    && pa.temporal_scope == pb.temporal_scope
                    && pa.spatial_scope == pb.spatial_scope
                {
                    continue;
                }
                let evidence_available =
                    evidence_covers_observable_in(evidence, obs, available_evidence_ids);

                let insufficient = matches!(
                    (&pa.predicate, &pb.predicate),
                    (PredictionPredicate::Unresolved { .. }, _)
                        | (_, PredictionPredicate::Unresolved { .. })
                );

                let robust = pa.uncertainty_assumptions == pb.uncertainty_assumptions
                    && pa.uncertainty_assumptions.is_empty();

                let status = if insufficient {
                    DiscriminatingStatus::InsufficientlyModeled
                } else if evidence_available {
                    DiscriminatingStatus::CurrentlyTestable
                } else if evidence.is_some() {
                    DiscriminatingStatus::Unavailable
                } else {
                    DiscriminatingStatus::PotentiallyDiscriminating
                };

                let mut conditions = Vec::new();
                conditions.extend(pa.observational_conditions.iter().cloned());
                conditions.extend(pb.observational_conditions.iter().cloned());

                let mut unsupported = Vec::new();
                if !robust {
                    unsupported
                        .push("prediction difference may depend on uncertainty assumptions".into());
                }

                out.push(DiscriminatingCandidate {
                    schema_version: DISCRIMINATING_SCHEMA_VERSION.into(),
                    observable: obs,
                    hypothesis_a_id: hyp_a_id.into(),
                    hypothesis_b_id: hyp_b_id.into(),
                    prediction_a_id: pa.prediction_id.clone(),
                    prediction_b_id: pb.prediction_id.clone(),
                    prediction_a_summary: summarize_pred(pa),
                    prediction_b_summary: summarize_pred(pb),
                    temporal_scope: pa.temporal_scope.clone().or(pb.temporal_scope.clone()),
                    spatial_scope: pa.spatial_scope.clone().or(pb.spatial_scope.clone()),
                    conditions_required: conditions,
                    evidence_available,
                    evidence_comparable: evidence_available,
                    robust_across_declared_uncertainty: robust,
                    status,
                    unsupported_assumptions: unsupported,
                });
            }
        }
    }
    out.sort_by(|a, b| {
        (&a.observable, &a.prediction_a_id, &a.prediction_b_id).cmp(&(
            &b.observable,
            &b.prediction_a_id,
            &b.prediction_b_id,
        ))
    });
    out
}

fn predicates_equivalent(a: &PredictionPredicate, b: &PredictionPredicate) -> bool {
    a == b
}

fn summarize_pred(p: &Prediction) -> String {
    format!("{:?} / {:?}", p.observable, p.predicate)
}

fn evidence_covers_observable_in(
    evidence: Option<&EvidenceCatalog>,
    obs: ObservableKind,
    available_ids: &[String],
) -> bool {
    let Some(cat) = evidence else {
        return false;
    };
    let key = match obs {
        ObservableKind::CacheEmptyAtTime => "empty",
        ObservableKind::SuccessfulAllocationOccurred => "successful_allocation",
        ObservableKind::ResourceInitialQuantity => "initial_quantity",
        ObservableKind::ResourceRemainingQuantity => "remaining_quantity",
        ObservableKind::AllocationAgentId => "agent_id",
        _ => return false,
    };
    available_ids.iter().any(|id| {
        cat.evidence.get(id).is_some_and(|e| match &e.content {
            crate::evidence::record::EvidenceContent::Structured { fields } => {
                fields.iter().any(|(k, _)| k == key || k.contains(key))
            }
            _ => false,
        })
    })
}
