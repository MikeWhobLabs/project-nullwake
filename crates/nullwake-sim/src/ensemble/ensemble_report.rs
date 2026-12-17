//! Machine-readable ensemble report + manifest.

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::hashutil::hash_json;

use super::execution::EnsembleRunResult;
use super::sampling::RNG_ALGORITHM_VERSION;
use super::scenario_design::EnsembleSpec;
use super::sensitivity::SensitivityReport;

pub const ENSEMBLE_REPORT_SCHEMA_VERSION: &str = "1.0.0";
pub const ENSEMBLE_MANIFEST_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnsembleReport {
    pub schema_version: String,
    pub experimental_question: String,
    pub synthetic_model_assumptions: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub parameter_bindings: Vec<String>,
    pub scenario_design: String,
    pub dependency_notes: Vec<String>,
    pub constraints_notes: Vec<String>,
    pub requested_scenarios: usize,
    pub successfully_evaluated: usize,
    pub failed_and_excluded: usize,
    pub failure_messages: Vec<String>,
    pub outcome_summary: String,
    pub sensitivity: Option<SensitivityReport>,
    pub quantization_sensitive: bool,
    pub numerical_limitations: Vec<String>,
    pub unsupported_conclusions: Vec<String>,
    pub reproducibility: ReproducibilityIds,
    pub probability_summary: Option<ProbabilitySummary>,
    pub run: EnsembleRunResult,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReproducibilityIds {
    pub ensemble_id: String,
    pub uncertainty_catalog_digest: String,
    pub binding_registry_digest: String,
    pub rng_algorithm_version: String,
    pub evidence_catalog_digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbabilitySummary {
    pub conditional_on_model: bool,
    pub sample_count: u64,
    pub failed_run_count: usize,
    pub event_definition: String,
    pub estimated_frequency: f64,
    pub monte_carlo_se: Option<f64>,
    pub estimator: String,
    pub disclaimer: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnsembleManifest {
    pub schema_version: String,
    pub ensemble_id: String,
    pub evidence_catalog_digest: Option<String>,
    pub uncertainty_catalog_digest: String,
    pub binding_registry_digest: String,
    pub scenario_design_digest: String,
    pub rng_algorithm_version: String,
    pub master_seed: Option<u64>,
    pub simulator_api_version: String,
    pub report_digest: String,
    pub integrity_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
}

impl EnsembleReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.digest = None;
        hash_json(&c)
    }

    pub fn human_summary(&self) -> String {
        format!(
            "Ensemble {} | design={} | requested={} succeeded={} failed={}\nQuestion: {}\n{}\nUnsupported: {}",
            self.reproducibility.ensemble_id,
            self.scenario_design,
            self.requested_scenarios,
            self.successfully_evaluated,
            self.failed_and_excluded,
            self.experimental_question,
            self.outcome_summary,
            self.unsupported_conclusions.join("; ")
        )
    }
}

pub fn build_report(
    spec: &EnsembleSpec,
    run: EnsembleRunResult,
    sensitivity: Option<SensitivityReport>,
    assumptions: Vec<String>,
) -> Result<EnsembleReport> {
    let failures: Vec<String> = run
        .records
        .iter()
        .filter_map(|r| {
            r.failure
                .as_ref()
                .map(|f| format!("{}: {}", r.scenario_id, f.message))
        })
        .collect();
    let quantization_sensitive = sensitivity
        .as_ref()
        .map(|s| !s.clock_findings.is_empty())
        .unwrap_or(false);

    let probability_summary = if run.allow_probability_summary {
        let n = run.succeeded as u64;
        let event_count = run
            .records
            .iter()
            .filter(|r| {
                r.outcome
                    .as_ref()
                    .map(|o| {
                        matches!(
                            o.categorical,
                            super::outcome::CategoricalResourceOutcome::AgentAWins
                        )
                    })
                    .unwrap_or(false)
            })
            .count() as f64;
        let p = if n > 0 { event_count / n as f64 } else { 0.0 };
        let se = if n > 0 {
            Some((p * (1.0 - p) / n as f64).sqrt())
        } else {
            None
        };
        Some(ProbabilitySummary {
            conditional_on_model: true,
            sample_count: n,
            failed_run_count: run.failed,
            event_definition: "agent_a_wins categorical".into(),
            estimated_frequency: p,
            monte_carlo_se: se,
            estimator: "iid Monte Carlo frequency under declared ProbabilityWeighted design".into(),
            disclaimer: "Conditional on the synthetic joint model only. Not historical probability. MC SE ≠ evidence/model/solver uncertainty.".into(),
        })
    } else {
        None
    };

    let mut report = EnsembleReport {
        schema_version: ENSEMBLE_REPORT_SCHEMA_VERSION.into(),
        experimental_question: spec.experimental_question.clone(),
        synthetic_model_assumptions: assumptions,
        evidence_refs: spec
            .evidence_catalog_ref
            .clone()
            .into_iter()
            .collect(),
        parameter_bindings: spec.binding_ids.clone(),
        scenario_design: format!("{:?}", spec.design.mode()),
        dependency_notes: vec![
            "Unknown dependence is not independence.".into(),
            "Correlation alone is not a joint distribution.".into(),
        ],
        constraints_notes: vec![
            "Invalid samples are not repaired or silently truncated.".into(),
        ],
        requested_scenarios: run.requested,
        successfully_evaluated: run.succeeded,
        failed_and_excluded: run.failed,
        failure_messages: failures,
        outcome_summary: format!(
            "{} successful scenario outcomes recorded; categorical and resource metrics in run records.",
            run.succeeded
        ),
        sensitivity,
        quantization_sensitive,
        numerical_limitations: vec![
            "Integer-second movement completion quantization.".into(),
            "f64 arithmetic without directed outward rounding.".into(),
        ],
        unsupported_conclusions: vec![
            "Simulation outcomes are not evidence of historical occurrence.".into(),
            "Unweighted grids do not justify probability statements.".into(),
        ],
        reproducibility: ReproducibilityIds {
            ensemble_id: spec.ensemble_id.clone(),
            uncertainty_catalog_digest: spec.uncertainty_catalog_digest.clone(),
            binding_registry_digest: spec.binding_registry_digest.clone(),
            rng_algorithm_version: RNG_ALGORITHM_VERSION.into(),
            evidence_catalog_digest: spec.evidence_catalog_digest.clone(),
        },
        probability_summary,
        run,
        digest: None,
    };
    report.digest = Some(report.compute_digest()?);
    Ok(report)
}

pub fn manifest_from_report(
    spec: &EnsembleSpec,
    report: &EnsembleReport,
    design_digest: &str,
    master_seed: Option<u64>,
) -> Result<EnsembleManifest> {
    Ok(EnsembleManifest {
        schema_version: ENSEMBLE_MANIFEST_SCHEMA_VERSION.into(),
        ensemble_id: spec.ensemble_id.clone(),
        evidence_catalog_digest: spec.evidence_catalog_digest.clone(),
        uncertainty_catalog_digest: spec.uncertainty_catalog_digest.clone(),
        binding_registry_digest: spec.binding_registry_digest.clone(),
        scenario_design_digest: design_digest.into(),
        rng_algorithm_version: RNG_ALGORITHM_VERSION.into(),
        master_seed,
        simulator_api_version: crate::API_VERSION.into(),
        report_digest: report.digest.clone().unwrap_or_default(),
        integrity_note: "Digests establish integrity of recorded content; absent trust_root does not establish authenticity of review claims.".into(),
        trust_root: None,
    })
}

pub fn verify_manifest(report: &EnsembleReport, trusted: &EnsembleManifest) -> Result<()> {
    let dig = report.compute_digest()?;
    if dig != trusted.report_digest {
        return Err(crate::error::NullwakeError::Validation(format!(
            "ensemble report digest mismatch: got {dig} trusted {}",
            trusted.report_digest
        )));
    }
    if report.reproducibility.ensemble_id != trusted.ensemble_id {
        return Err(crate::error::NullwakeError::Validation(
            "ensemble_id mismatch".into(),
        ));
    }
    Ok(())
}
