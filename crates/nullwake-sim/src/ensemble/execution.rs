//! Ensemble execution through the authoritative SimulationEngine.

use std::collections::BTreeMap;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::config::{AgentPolicyConfig, ExperimentConfig};
use crate::engine::SimulationEngine;
use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::space::Position2;
use crate::uncertainty::UncertaintyCatalog;

use super::outcome::{extract_outcomes, EnsembleOutcome};
use super::parameter_binding::{
    apply_assignment, default_parameter_registry, ReviewedBindingRegistry,
};
use super::sampling::RNG_ALGORITHM_VERSION;
use super::scenario_design::{
    generate_assignments, EnsembleSpec, ExecutionMode, ScenarioAssignment, ScenarioDesign,
};

pub use super::scenario_design::ExecutionMode as ExecMode;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioFailureKind {
    UnapprovedBinding,
    InvalidAssignment,
    ConstraintViolation,
    InsufficientJointDistribution,
    UnsupportedSampling,
    SimulationFailure,
    UnknownModel,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioFailure {
    pub kind: ScenarioFailureKind,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioExecutionRecord {
    pub ensemble_id: String,
    pub scenario_id: String,
    pub sample_index: Option<u64>,
    pub assignment_digest: String,
    pub binding_digests: BTreeMap<String, String>,
    pub uncertainty_model_digests: BTreeMap<String, String>,
    pub config_digest: Option<String>,
    pub engine_api_version: String,
    pub decision_log_digest: Option<String>,
    pub final_state_hash: Option<String>,
    pub outcome: Option<EnsembleOutcome>,
    pub failure: Option<ScenarioFailure>,
    pub rng_algorithm_version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnsembleRunResult {
    pub ensemble_id: String,
    pub design_mode: String,
    pub requested: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub records: Vec<ScenarioExecutionRecord>,
    pub allow_probability_summary: bool,
    pub timing_ms: EnsembleTiming,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnsembleTiming {
    pub assignment_generation_ms: f64,
    pub validation_ms: f64,
    pub simulation_ms: f64,
    pub outcome_ms: f64,
    pub total_ms: f64,
}

fn classify_err(msg: &str) -> ScenarioFailureKind {
    let m = msg.to_lowercase();
    if m.contains("unreviewed") || m.contains("default-deny") {
        ScenarioFailureKind::UnapprovedBinding
    } else if m.contains("insufficientjointdistribution") || m.contains("joint") {
        ScenarioFailureKind::InsufficientJointDistribution
    } else if m.contains("unknown model") || m.contains("cannot sample unknown") {
        ScenarioFailureKind::UnknownModel
    } else if m.contains("constraint") || m.contains("support conflict") {
        ScenarioFailureKind::ConstraintViolation
    } else if m.contains("unsupported") || m.contains("not a probability") {
        ScenarioFailureKind::UnsupportedSampling
    } else if m.contains("assignment") || m.contains("conflicting") || m.contains("invalid") {
        ScenarioFailureKind::InvalidAssignment
    } else {
        ScenarioFailureKind::SimulationFailure
    }
}

fn known_flags(cfg: &ExperimentConfig) -> Vec<(String, bool)> {
    cfg.agents
        .iter()
        .map(|a| {
            let known = match &a.policy {
                Some(AgentPolicyConfig::CacheExpedition {
                    known_x_m,
                    known_y_m,
                    ..
                }) => known_x_m.is_some() && known_y_m.is_some(),
                _ => false,
            };
            (a.agent_id.clone(), known)
        })
        .collect()
}

/// Materialize a config from an assignment (all bindings must be reviewed).
pub fn materialize_config(
    base: &ExperimentConfig,
    assignment: &ScenarioAssignment,
    bindings: &ReviewedBindingRegistry,
    unc: &UncertaintyCatalog,
) -> Result<ExperimentConfig> {
    let registry = default_parameter_registry();
    let mut writes = Vec::new();
    for w in &assignment.writes {
        let b = bindings.bindings.get(&w.binding_id).ok_or_else(|| {
            NullwakeError::Validation(format!("missing binding {}", w.binding_id))
        })?;
        b.require_executable(&registry, unc)?;
        writes.push((
            w.target_id,
            w.resource_id.clone(),
            w.agent_id.clone(),
            w.value.clone(),
        ));
    }
    apply_assignment(base, &writes)
}

pub fn execute_scenario(
    ensemble_id: &str,
    base: &ExperimentConfig,
    assignment: &ScenarioAssignment,
    bindings: &ReviewedBindingRegistry,
    unc: &UncertaintyCatalog,
) -> ScenarioExecutionRecord {
    let mut binding_digests = BTreeMap::new();
    let mut model_digests = BTreeMap::new();
    for bid in assignment.values.keys() {
        if let Some(b) = bindings.bindings.get(bid) {
            binding_digests.insert(
                bid.clone(),
                b.digest.clone().unwrap_or_else(|| "missing".into()),
            );
            if let Some(m) = unc.models.get(&b.uncertainty_model_id) {
                model_digests.insert(
                    b.uncertainty_model_id.clone(),
                    m.digest
                        .clone()
                        .unwrap_or_else(|| m.compute_digest().unwrap_or_else(|_| "?".into())),
                );
            }
        }
    }

    match materialize_config(base, assignment, bindings, unc) {
        Err(e) => ScenarioExecutionRecord {
            ensemble_id: ensemble_id.into(),
            scenario_id: assignment.scenario_id.clone(),
            sample_index: assignment.sample_index,
            assignment_digest: assignment.assignment_digest.clone().unwrap_or_default(),
            binding_digests,
            uncertainty_model_digests: model_digests,
            config_digest: None,
            engine_api_version: crate::API_VERSION.into(),
            decision_log_digest: None,
            final_state_hash: None,
            outcome: None,
            failure: Some(ScenarioFailure {
                kind: classify_err(&e.to_string()),
                message: e.to_string(),
            }),
            rng_algorithm_version: RNG_ALGORITHM_VERSION.into(),
        },
        Ok(cfg) => match SimulationEngine::run(&cfg) {
            Err(e) => ScenarioExecutionRecord {
                ensemble_id: ensemble_id.into(),
                scenario_id: assignment.scenario_id.clone(),
                sample_index: assignment.sample_index,
                assignment_digest: assignment.assignment_digest.clone().unwrap_or_default(),
                binding_digests,
                uncertainty_model_digests: model_digests,
                config_digest: Some(cfg.config_digest()),
                engine_api_version: crate::API_VERSION.into(),
                decision_log_digest: None,
                final_state_hash: None,
                outcome: None,
                failure: Some(ScenarioFailure {
                    kind: ScenarioFailureKind::SimulationFailure,
                    message: e.to_string(),
                }),
                rng_algorithm_version: RNG_ALGORITHM_VERSION.into(),
            },
            Ok(result) => {
                let speeds: Vec<_> = cfg
                    .agents
                    .iter()
                    .map(|a| (a.agent_id.clone(), a.walk_speed_m_s))
                    .collect();
                let inits: Vec<_> = cfg
                    .agents
                    .iter()
                    .map(|a| {
                        (
                            a.agent_id.clone(),
                            Position2::new(a.initial_x_m, a.initial_y_m),
                        )
                    })
                    .collect();
                let cache = cfg.resources.first().map(|r| Position2::new(r.x_m, r.y_m));
                let known = known_flags(&cfg);
                let outcome = extract_outcomes(
                    &assignment.scenario_id,
                    &result,
                    &speeds,
                    &inits,
                    cache,
                    &known,
                )
                .ok();
                ScenarioExecutionRecord {
                    ensemble_id: ensemble_id.into(),
                    scenario_id: assignment.scenario_id.clone(),
                    sample_index: assignment.sample_index,
                    assignment_digest: assignment.assignment_digest.clone().unwrap_or_default(),
                    binding_digests,
                    uncertainty_model_digests: model_digests,
                    config_digest: Some(result.config_digest.clone()),
                    engine_api_version: crate::API_VERSION.into(),
                    decision_log_digest: hash_json(&result.decision_log).ok(),
                    final_state_hash: Some(result.final_state_hash.clone()),
                    outcome,
                    failure: None,
                    rng_algorithm_version: RNG_ALGORITHM_VERSION.into(),
                }
            }
        },
    }
}

pub fn execute_ensemble(
    spec: &EnsembleSpec,
    base: &ExperimentConfig,
    bindings: &ReviewedBindingRegistry,
    unc: &UncertaintyCatalog,
) -> Result<EnsembleRunResult> {
    let t0 = Instant::now();
    let t_assign = Instant::now();
    let assignments = generate_assignments(&spec.ensemble_id, &spec.design, bindings, unc);
    let assignments = match assignments {
        Ok(a) => a,
        Err(e) => {
            // Entire design refused (e.g. joint sampling)
            return Ok(EnsembleRunResult {
                ensemble_id: spec.ensemble_id.clone(),
                design_mode: format!("{:?}", spec.design.mode()),
                requested: 0,
                succeeded: 0,
                failed: 1,
                records: vec![ScenarioExecutionRecord {
                    ensemble_id: spec.ensemble_id.clone(),
                    scenario_id: format!("{}-design-refused", spec.ensemble_id),
                    sample_index: None,
                    assignment_digest: String::new(),
                    binding_digests: BTreeMap::new(),
                    uncertainty_model_digests: BTreeMap::new(),
                    config_digest: None,
                    engine_api_version: crate::API_VERSION.into(),
                    decision_log_digest: None,
                    final_state_hash: None,
                    outcome: None,
                    failure: Some(ScenarioFailure {
                        kind: classify_err(&e.to_string()),
                        message: e.to_string(),
                    }),
                    rng_algorithm_version: RNG_ALGORITHM_VERSION.into(),
                }],
                allow_probability_summary: false,
                timing_ms: EnsembleTiming {
                    assignment_generation_ms: t_assign.elapsed().as_secs_f64() * 1000.0,
                    validation_ms: 0.0,
                    simulation_ms: 0.0,
                    outcome_ms: 0.0,
                    total_ms: t0.elapsed().as_secs_f64() * 1000.0,
                },
            });
        }
    };
    let assignment_generation_ms = t_assign.elapsed().as_secs_f64() * 1000.0;

    let mut records = Vec::new();
    let mut sim_ms = 0.0;
    let mut out_ms = 0.0;
    let mut succeeded = 0usize;
    let mut failed = 0usize;

    for a in &assignments {
        let ts = Instant::now();
        let rec = execute_scenario(&spec.ensemble_id, base, a, bindings, unc);
        sim_ms += ts.elapsed().as_secs_f64() * 1000.0;
        if rec.failure.is_some() {
            failed += 1;
            if matches!(spec.execution_mode, ExecutionMode::FailFast) {
                records.push(rec);
                // Still record remaining as not run? Fail-fast stops.
                break;
            }
        } else {
            succeeded += 1;
            out_ms += 0.0; // included in execute_scenario
        }
        records.push(rec);
    }

    // Canonical order by scenario_id
    records.sort_by(|a, b| a.scenario_id.cmp(&b.scenario_id));

    Ok(EnsembleRunResult {
        ensemble_id: spec.ensemble_id.clone(),
        design_mode: format!("{:?}", spec.design.mode()),
        requested: assignments.len(),
        succeeded,
        failed,
        records,
        allow_probability_summary: matches!(
            spec.design,
            ScenarioDesign::ProbabilityWeighted { .. }
        ) && failed == 0,
        timing_ms: EnsembleTiming {
            assignment_generation_ms,
            validation_ms: 0.0,
            simulation_ms: sim_ms,
            outcome_ms: out_ms,
            total_ms: t0.elapsed().as_secs_f64() * 1000.0,
        },
    })
}

/// Re-run a single scenario by ID from a prior assignment list.
pub fn rerun_scenario_by_id(
    ensemble_id: &str,
    scenario_id: &str,
    assignments: &[ScenarioAssignment],
    base: &ExperimentConfig,
    bindings: &ReviewedBindingRegistry,
    unc: &UncertaintyCatalog,
) -> Result<ScenarioExecutionRecord> {
    let a = assignments
        .iter()
        .find(|x| x.scenario_id == scenario_id)
        .ok_or_else(|| NullwakeError::Validation(format!("scenario '{scenario_id}' not found")))?;
    Ok(execute_scenario(ensemble_id, base, a, bindings, unc))
}

// helper used above — ExperimentConfig may not have config_digest method
trait ConfigDigestExt {
    fn config_digest(&self) -> String;
}

impl ConfigDigestExt for ExperimentConfig {
    fn config_digest(&self) -> String {
        hash_json(self).unwrap_or_else(|_| "hash-error".into())
    }
}
