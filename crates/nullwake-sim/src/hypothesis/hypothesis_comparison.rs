//! Versioned hypothesis comparison reports — no automatic winner.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::evidence::catalog::EvidenceCatalog;
use crate::evidence::conflict::{detect_conflicts, ConflictReport};
use crate::evidence::independence::{assess_independence, IndependenceKind, IndependenceReport};
use crate::evidence::record::SourceRef;
use crate::hashutil::hash_json;
use crate::output::ENGINE_VERSION;

use super::compatibility::{
    compare_prediction_to_observation, observation_from_evidence, ComparisonObservation,
    CompatibilityAssessment, CompatibilityResult,
};
use super::discriminating::{find_discriminating_observables, DiscriminatingCandidate};
use super::hypothesis_catalog::HypothesisCatalog;
use super::hypothesis_def::{AssumptionLedger, Hypothesis};
use super::prediction::{ObservableKind, Prediction, PredictionSet};

pub const COMPARISON_REPORT_SCHEMA_VERSION: &str = "1.0.0";
pub const COMPARISON_METHOD_VERSION: &str = "m6d-compat-1.0.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidenceSelectionSnapshot {
    pub snapshot_id: String,
    #[serde(default)]
    pub available_at_construction: Vec<String>,
    #[serde(default)]
    pub selected_for_evaluation: Vec<String>,
    #[serde(default)]
    pub withheld: Vec<String>,
    #[serde(default)]
    pub added_after_revision: Vec<String>,
    pub trust_limitation: String,
}

impl Default for EvidenceSelectionSnapshot {
    fn default() -> Self {
        Self {
            snapshot_id: String::new(),
            available_at_construction: vec![],
            selected_for_evaluation: vec![],
            withheld: vec![],
            added_after_revision: vec![],
            trust_limitation: "Evidence selection is recorded locally; the system cannot \
                authenticate that an analyst was unaware of withheld evidence."
                .into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NumericalSensitivityNote {
    pub prediction_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ideal_arrival: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_arrival: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantization_delay: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arbitration_order: Option<u32>,
    pub clock_quantization_dependent: bool,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparisonReport {
    pub schema_version: String,
    pub investigation_id: String,
    pub comparison_method_version: String,
    pub engine_version: String,
    #[serde(default)]
    pub evaluated_hypotheses: Vec<String>,
    #[serde(default)]
    pub prediction_set_versions: BTreeMap<String, u32>,
    #[serde(default)]
    pub prediction_set_digests: BTreeMap<String, String>,
    pub evaluation_snapshot_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_catalog_digest: Option<String>,
    pub evidence_selection: EvidenceSelectionSnapshot,
    #[serde(default)]
    pub assumption_ledgers: BTreeMap<String, AssumptionLedger>,
    #[serde(default)]
    pub reviewed_binding_refs: Vec<String>,
    #[serde(default)]
    pub simulation_config_digests: BTreeMap<String, String>,
    #[serde(default)]
    pub prediction_provenance: Vec<String>,
    #[serde(default)]
    pub comparisons: Vec<CompatibilityAssessment>,
    #[serde(default)]
    pub compatible_prediction_ids: Vec<String>,
    #[serde(default)]
    pub incompatible_prediction_ids: Vec<String>,
    #[serde(default)]
    pub partially_compatible_prediction_ids: Vec<String>,
    #[serde(default)]
    pub untested_prediction_ids: Vec<String>,
    #[serde(default)]
    pub unsupported_prediction_ids: Vec<String>,
    #[serde(default)]
    pub contradictory_evidence: Vec<ConflictReport>,
    #[serde(default)]
    pub source_dependency_findings: Vec<IndependenceReport>,
    #[serde(default)]
    pub discriminating_observables: Vec<DiscriminatingCandidate>,
    #[serde(default)]
    pub numerical_sensitivity: Vec<NumericalSensitivityNote>,
    #[serde(default)]
    pub unresolved_questions: Vec<String>,
    pub provenance_integrity_status: String,
    /// Descriptive counts only — not probability or evidentiary strength.
    pub compatible_count_descriptive: usize,
    pub incompatible_count_descriptive: usize,
    pub no_automatic_winner: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl ComparisonReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.digest = None;
        hash_json(&c)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.digest = Some(self.compute_digest()?);
        Ok(self)
    }
}

pub struct ComparisonInput<'a> {
    pub investigation_id: String,
    pub evaluation_snapshot_id: String,
    pub hypothesis_catalog: &'a HypothesisCatalog,
    pub hypothesis_ids: Vec<String>,
    pub evidence: &'a EvidenceCatalog,
    pub evidence_selection: EvidenceSelectionSnapshot,
    /// prediction_id → evidence_id mapping for this evaluation
    pub prediction_evidence_map: BTreeMap<String, String>,
    /// Optional authored/sim ComparisonObservation overrides keyed by prediction_id
    pub observation_overrides: BTreeMap<String, ComparisonObservation>,
    pub simulation_config_digests: BTreeMap<String, String>,
    pub reviewed_binding_refs: Vec<String>,
    pub numerical_sensitivity: Vec<NumericalSensitivityNote>,
}

pub fn build_comparison_report(input: ComparisonInput<'_>) -> Result<ComparisonReport> {
    // Canonical order: sorting hypothesis IDs makes evaluation order irrelevant to digests.
    let mut hypothesis_ids = input.hypothesis_ids.clone();
    hypothesis_ids.sort();

    let mut hypotheses: Vec<&Hypothesis> = Vec::new();
    let mut prediction_sets: Vec<&PredictionSet> = Vec::new();
    let mut assumption_ledgers = BTreeMap::new();
    let mut prediction_set_versions = BTreeMap::new();
    let mut prediction_set_digests = BTreeMap::new();
    let mut prediction_provenance = Vec::new();

    for hid in &hypothesis_ids {
        let h = input
            .hypothesis_catalog
            .hypotheses
            .get(hid)
            .ok_or_else(|| NullwakeError::Validation(format!("unknown hypothesis {hid}")))?;
        hypotheses.push(h);
        assumption_ledgers.insert(hid.clone(), h.assumptions.clone());
        for psid in &h.prediction_set_ids {
            if let Some(set) = input.hypothesis_catalog.prediction_sets.get(psid) {
                prediction_sets.push(set);
                prediction_set_versions.insert(psid.clone(), set.version);
                if let Some(d) = &set.digest {
                    prediction_set_digests.insert(psid.clone(), d.clone());
                }
                for p in set.predictions.values() {
                    prediction_provenance.push(format!(
                        "{}:{}:{}",
                        p.prediction_id,
                        p.generation_method,
                        p.lock_kind_label()
                    ));
                }
            }
        }
    }

    let mut comparisons = Vec::new();
    let mut compatible = Vec::new();
    let mut incompatible = Vec::new();
    let mut partial = Vec::new();
    let mut untested = Vec::new();
    let mut unsupported = Vec::new();
    let mut unresolved = Vec::new();

    for set in &prediction_sets {
        for pred in set.predictions.values() {
            let assessment = evaluate_one(
                pred,
                input.evidence,
                &input.evidence_selection,
                &input.prediction_evidence_map,
                &input.observation_overrides,
            )?;
            match assessment.result {
                CompatibilityResult::Compatible => compatible.push(pred.prediction_id.clone()),
                CompatibilityResult::Incompatible => {
                    incompatible.push(pred.prediction_id.clone());
                    unresolved.push(format!(
                        "incompatibility of {} is conditional on model/assumptions/comparator",
                        pred.prediction_id
                    ));
                }
                CompatibilityResult::PartiallyCompatible => {
                    partial.push(pred.prediction_id.clone())
                }
                CompatibilityResult::NotTested => untested.push(pred.prediction_id.clone()),
                CompatibilityResult::InsufficientContext | CompatibilityResult::NotComparable => {
                    untested.push(pred.prediction_id.clone());
                    unresolved.push(format!(
                        "{}: {}",
                        pred.prediction_id, assessment.explanation
                    ));
                }
                CompatibilityResult::UnsupportedModel => {
                    unsupported.push(pred.prediction_id.clone())
                }
            }
            comparisons.push(assessment);
        }
    }

    comparisons.sort_by(|a, b| a.prediction_id.cmp(&b.prediction_id));
    compatible.sort();
    incompatible.sort();
    partial.sort();
    untested.sort();
    unsupported.sort();

    // Conflicts among claims that reference selected evidence (conservative).
    let selected_set: std::collections::BTreeSet<_> = input
        .evidence_selection
        .selected_for_evaluation
        .iter()
        .cloned()
        .collect();
    let claims: Vec<_> = input
        .evidence
        .claims
        .values()
        .filter(|c| {
            c.supporting_evidence
                .iter()
                .any(|e| selected_set.contains(e))
                || c.disputing_evidence
                    .iter()
                    .any(|e| selected_set.contains(e))
        })
        .cloned()
        .collect();
    let contradictory: Vec<ConflictReport> = detect_conflicts(&claims, false)
        .into_iter()
        .filter(|r| {
            matches!(
                r.classification,
                crate::evidence::conflict::ConflictClassification::Contradiction
            )
        })
        .collect();

    // Source dependency: compare pairs of selected evidence
    let mut source_deps = Vec::new();
    let ids = &input.evidence_selection.selected_for_evaluation;
    for i in 0..ids.len() {
        for j in (i + 1)..ids.len() {
            let ea = &ids[i];
            let eb = &ids[j];
            let sa = input
                .evidence
                .evidence
                .get(ea)
                .and_then(|e| match &e.source {
                    SourceRef::Source(s) => Some(s.clone()),
                    _ => None,
                });
            let sb = input
                .evidence
                .evidence
                .get(eb)
                .and_then(|e| match &e.source {
                    SourceRef::Source(s) => Some(s.clone()),
                    _ => None,
                });
            let report = assess_independence(
                ea,
                sa.as_ref(),
                eb,
                sb.as_ref(),
                &input.evidence.sources,
                &input.evidence.edges,
            );
            if matches!(
                report.kind,
                IndependenceKind::Dependent | IndependenceKind::Unknown
            ) {
                source_deps.push(report);
            }
        }
    }

    // Discriminating observables for first pair (if ≥2)
    let mut discriminating = Vec::new();
    if prediction_sets.len() >= 2 {
        discriminating = find_discriminating_observables(
            &hypothesis_ids[0],
            prediction_sets[0],
            &hypothesis_ids.get(1).cloned().unwrap_or_default(),
            prediction_sets[1],
            Some(input.evidence),
            &input.evidence_selection.selected_for_evaluation,
        );
    }

    if compatible.len() >= 2
        && hypothesis_ids.len() >= 2
        && discriminating.iter().all(|d| !d.evidence_available)
    {
        unresolved.push(
            "shared observations do not discriminate between evaluated hypotheses; \
             both compatible ≠ equally probable"
                .into(),
        );
    }

    if !incompatible.is_empty() {
        unresolved.push(
            "incompatible predictions are conditional on model/assumptions/comparator; \
             a single incompatible prediction is not a global declaration that the \
             entire hypothesis is false"
                .into(),
        );
    }

    let evidence_digest = input.evidence.compute_digest().ok();

    ComparisonReport {
        schema_version: COMPARISON_REPORT_SCHEMA_VERSION.into(),
        investigation_id: input.investigation_id,
        comparison_method_version: COMPARISON_METHOD_VERSION.into(),
        engine_version: ENGINE_VERSION.into(),
        evaluated_hypotheses: hypothesis_ids,
        prediction_set_versions,
        prediction_set_digests,
        evaluation_snapshot_id: input.evaluation_snapshot_id,
        evidence_catalog_digest: evidence_digest,
        evidence_selection: input.evidence_selection,
        assumption_ledgers,
        reviewed_binding_refs: input.reviewed_binding_refs,
        simulation_config_digests: input.simulation_config_digests,
        prediction_provenance,
        comparisons,
        compatible_count_descriptive: compatible.len(),
        incompatible_count_descriptive: incompatible.len(),
        compatible_prediction_ids: compatible,
        incompatible_prediction_ids: incompatible,
        partially_compatible_prediction_ids: partial,
        untested_prediction_ids: untested,
        unsupported_prediction_ids: unsupported,
        contradictory_evidence: contradictory,
        source_dependency_findings: source_deps,
        discriminating_observables: discriminating,
        numerical_sensitivity: input.numerical_sensitivity,
        unresolved_questions: unresolved,
        provenance_integrity_status: "integrity digests present; authenticated trust not claimed"
            .into(),
        no_automatic_winner: true,
        digest: None,
    }
    .with_digest()
}

fn evaluate_one(
    pred: &Prediction,
    evidence: &EvidenceCatalog,
    selection: &EvidenceSelectionSnapshot,
    map: &BTreeMap<String, String>,
    overrides: &BTreeMap<String, ComparisonObservation>,
) -> Result<CompatibilityAssessment> {
    if let Some(obs) = overrides.get(&pred.prediction_id) {
        return compare_prediction_to_observation(pred, Some(obs));
    }
    if let Some(eid) = map.get(&pred.prediction_id) {
        if !selection.selected_for_evaluation.contains(eid) {
            return compare_prediction_to_observation(pred, None);
        }
        let rec = evidence.evidence.get(eid).ok_or_else(|| {
            NullwakeError::Validation(format!("mapped evidence '{eid}' missing from catalog"))
        })?;
        let obs = observation_from_evidence(rec, pred.observable, None)?;
        return compare_prediction_to_observation(pred, Some(&obs));
    }
    // Auto-match by observable among selected evidence when no explicit map
    for eid in &selection.selected_for_evaluation {
        if let Some(rec) = evidence.evidence.get(eid) {
            if evidence_matches_observable(rec, pred.observable) {
                let obs = observation_from_evidence(rec, pred.observable, None)?;
                return compare_prediction_to_observation(pred, Some(&obs));
            }
        }
    }
    compare_prediction_to_observation(pred, None)
}

fn evidence_matches_observable(
    rec: &crate::evidence::record::EvidenceRecord,
    obs: ObservableKind,
) -> bool {
    use crate::evidence::record::EvidenceContent;
    let key = match obs {
        ObservableKind::CacheEmptyAtTime => "empty",
        ObservableKind::SuccessfulAllocationOccurred => "successful_allocation",
        ObservableKind::ResourceInitialQuantity => "initial_quantity",
        ObservableKind::ResourceRemainingQuantity => "remaining",
        _ => return false,
    };
    match &rec.content {
        EvidenceContent::Structured { fields } => fields.iter().any(|(k, _)| k.contains(key)),
        _ => false,
    }
}

trait LockKindLabel {
    fn lock_kind_label(&self) -> &'static str;
}

impl LockKindLabel for Prediction {
    fn lock_kind_label(&self) -> &'static str {
        use super::prediction::PredictionLockKind::*;
        match self.lock_kind {
            ProspectiveLocked => "prospective_locked",
            Retrospective => "retrospective",
            RevisedPostHoc => "revised_post_hoc",
        }
    }
}
