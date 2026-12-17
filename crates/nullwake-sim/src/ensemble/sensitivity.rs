//! Descriptive sensitivity analysis — not likelihood or historical confidence.

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::hashutil::hash_json;

use super::execution::ScenarioExecutionRecord;
use super::outcome::CategoricalResourceOutcome;

pub const SENSITIVITY_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfatResult {
    pub parameter: String,
    pub base_value: f64,
    pub levels: Vec<f64>,
    pub outcome_metric: String,
    pub values: Vec<f64>,
    pub deltas: Vec<f64>,
    pub units_note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FiniteDifferenceResult {
    pub parameter: String,
    pub base_value: f64,
    pub perturbation: f64,
    pub method: String,
    pub metric: String,
    pub forward_difference: f64,
    pub units: String,
    pub numeric_resolution_note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactorialEffect {
    pub metric: String,
    pub coding: String,
    pub main_a: f64,
    pub main_b: f64,
    pub interaction: f64,
    pub interpretation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CategoricalTransition {
    pub parameter: String,
    pub from_value: f64,
    pub to_value: f64,
    pub from_outcome: CategoricalResourceOutcome,
    pub to_outcome: CategoricalResourceOutcome,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RobustnessRegion {
    pub outcome: CategoricalResourceOutcome,
    pub parameter: String,
    pub observed_min: f64,
    pub observed_max: f64,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClockQuantizationFinding {
    pub scenario_id: String,
    pub agent_id: String,
    pub ideal_arrival_seconds: f64,
    pub scheduled_arrival_unix_seconds: i64,
    pub quantization_delay_seconds: f64,
    pub allocated: u64,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensitivityReport {
    pub schema_version: String,
    pub distinction: SensitivityDistinction,
    pub ofat: Vec<OfatResult>,
    pub finite_differences: Vec<FiniteDifferenceResult>,
    pub factorial_effects: Vec<FactorialEffect>,
    pub categorical_transitions: Vec<CategoricalTransition>,
    pub robustness_regions: Vec<RobustnessRegion>,
    pub clock_findings: Vec<ClockQuantizationFinding>,
    pub unsupported_conclusions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensitivityDistinction {
    pub sensitivity: String,
    pub probability_under_model: String,
    pub evidence_compatibility: String,
}

impl Default for SensitivityDistinction {
    fn default() -> Self {
        Self {
            sensitivity: "How strongly an outcome changes when an input changes (descriptive under the evaluated design).".into(),
            probability_under_model: "How frequently an outcome is expected under an explicit probability model — not from grids.".into(),
            evidence_compatibility: "Whether an explanation is consistent with available evidence — not established by simulation alone.".into(),
        }
    }
}

impl SensitivityReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.digest = None;
        hash_json(&c)
    }
}

fn metric_total_allocated(rec: &ScenarioExecutionRecord) -> Option<f64> {
    rec.outcome.as_ref().map(|o| o.group.total_allocated as f64)
}

fn metric_a_alloc(rec: &ScenarioExecutionRecord) -> Option<f64> {
    rec.outcome.as_ref().and_then(|o| {
        o.agents
            .iter()
            .find(|a| a.agent_id == "agent-a")
            .map(|a| a.allocated_quantity as f64)
    })
}

/// One-factor-at-a-time: records must share a single varying numeric parameter key in a sidecar map.
pub fn ofat_from_pairs(
    parameter: &str,
    levels: &[(f64, &ScenarioExecutionRecord)],
    metric_name: &str,
    metric: fn(&ScenarioExecutionRecord) -> Option<f64>,
) -> Option<OfatResult> {
    if levels.len() < 2 {
        return None;
    }
    let base = levels[0].0;
    let mut values = Vec::new();
    let mut deltas = Vec::new();
    let mut lv = Vec::new();
    let y0 = metric(levels[0].1)?;
    for (x, rec) in levels {
        let y = metric(rec)?;
        lv.push(*x);
        values.push(y);
        deltas.push(y - y0);
    }
    Some(OfatResult {
        parameter: parameter.into(),
        base_value: base,
        levels: lv,
        outcome_metric: metric_name.into(),
        values,
        deltas,
        units_note: "Outcome units follow the metric; parameter units are SI as bound.".into(),
    })
}

pub fn forward_difference(y0: f64, y1: f64, h: f64) -> f64 {
    (y1 - y0) / h
}

/// 2×2 factorial with levels coded −1/+1 for factors A and B.
/// Interaction = 0.25 * (y−− + y++ − y−+ − y+−) under Yates coding.
pub fn factorial_2x2(y_mm: f64, y_mp: f64, y_pm: f64, y_pp: f64, metric: &str) -> FactorialEffect {
    let main_a = 0.5 * ((y_pm + y_pp) - (y_mm + y_mp));
    let main_b = 0.5 * ((y_mp + y_pp) - (y_mm + y_pm));
    let interaction = 0.5 * ((y_pp - y_pm) - (y_mp - y_mm));
    FactorialEffect {
        metric: metric.into(),
        coding: "levels coded as -1/+1; main = 0.5*((+)-(−)); interaction = 0.5*((pp-pm)-(mp-mm))"
            .into(),
        main_a,
        main_b,
        interaction,
        interpretation: "Descriptive effects under the declared factorial design — not likelihood."
            .into(),
    }
}

pub fn analyze_sensitivity(
    records: &[ScenarioExecutionRecord],
    ofat_param_values: &[(String, f64)], // parallel to successful records order by scenario_id filter
) -> Result<SensitivityReport> {
    let success: Vec<&ScenarioExecutionRecord> = records
        .iter()
        .filter(|r| r.failure.is_none() && r.outcome.is_some())
        .collect();

    let mut ofat = Vec::new();
    // Group by ofat_param_values if provided aligned by scenario_id sort
    if ofat_param_values.len() == success.len() && !success.is_empty() {
        let param = ofat_param_values[0].0.clone();
        let pairs: Vec<(f64, &ScenarioExecutionRecord)> = ofat_param_values
            .iter()
            .zip(success.iter())
            .map(|((_, v), r)| (*v, *r))
            .collect();
        if let Some(r) = ofat_from_pairs(&param, &pairs, "total_allocated", metric_total_allocated)
        {
            ofat.push(r);
        }
        if let Some(r) = ofat_from_pairs(&param, &pairs, "agent_a_allocated", metric_a_alloc) {
            ofat.push(r);
        }
    }

    let mut finite_differences = Vec::new();
    if ofat_param_values.len() >= 2 && success.len() >= 2 {
        let h = ofat_param_values[1].1 - ofat_param_values[0].1;
        if h.abs() > 0.0 {
            if let (Some(y0), Some(y1)) = (
                metric_total_allocated(success[0]),
                metric_total_allocated(success[1]),
            ) {
                finite_differences.push(FiniteDifferenceResult {
                    parameter: ofat_param_values[0].0.clone(),
                    base_value: ofat_param_values[0].1,
                    perturbation: h,
                    method: "forward".into(),
                    metric: "total_allocated".into(),
                    forward_difference: forward_difference(y0, y1, h),
                    units: "allocated_units / parameter_unit".into(),
                    numeric_resolution_note:
                        "Local difference only; meaningless for discontinuous categorical jumps."
                            .into(),
                });
            }
        }
    }

    let mut categorical_transitions = Vec::new();
    if ofat_param_values.len() == success.len() {
        for i in 0..success.len().saturating_sub(1) {
            let v0 = ofat_param_values[i].1;
            let v1 = ofat_param_values[i + 1].1;
            let r0 = success[i];
            let r1 = success[i + 1];
            if let (Some(o0), Some(o1)) = (&r0.outcome, &r1.outcome) {
                if o0.categorical != o1.categorical {
                    categorical_transitions.push(CategoricalTransition {
                        parameter: ofat_param_values[0].0.clone(),
                        from_value: v0,
                        to_value: v1,
                        from_outcome: o0.categorical,
                        to_outcome: o1.categorical,
                    });
                }
            }
        }
    }

    // Robustness: contiguous regions of same categorical outcome along OFAT
    let mut robustness_regions = Vec::new();
    if ofat_param_values.len() == success.len() && !success.is_empty() {
        let mut i = 0;
        while i < success.len() {
            let cat = success[i].outcome.as_ref().unwrap().categorical;
            let start = ofat_param_values[i].1;
            let mut j = i + 1;
            while j < success.len() && success[j].outcome.as_ref().unwrap().categorical == cat {
                j += 1;
            }
            let end = ofat_param_values[j - 1].1;
            robustness_regions.push(RobustnessRegion {
                outcome: cat,
                parameter: ofat_param_values[0].0.clone(),
                observed_min: start.min(end),
                observed_max: start.max(end),
                label: "observed robustness over the evaluated design".into(),
            });
            i = j;
        }
    }

    let mut clock_findings = Vec::new();
    for r in &success {
        if let Some(o) = &r.outcome {
            for a in &o.agents {
                if let (Some(ideal), Some(sched), Some(delay)) = (
                    a.ideal_arrival_seconds,
                    a.scheduled_arrival_unix_seconds,
                    a.quantization_delay_seconds,
                ) {
                    if delay.abs() > 1e-9 {
                        clock_findings.push(ClockQuantizationFinding {
                            scenario_id: r.scenario_id.clone(),
                            agent_id: a.agent_id.clone(),
                            ideal_arrival_seconds: ideal,
                            scheduled_arrival_unix_seconds: sched,
                            quantization_delay_seconds: delay,
                            allocated: a.allocated_quantity,
                            note: "Integer-second scheduling vs continuous ideal travel time."
                                .into(),
                        });
                    }
                }
            }
        }
    }

    let mut report = SensitivityReport {
        schema_version: SENSITIVITY_SCHEMA_VERSION.into(),
        distinction: SensitivityDistinction::default(),
        ofat,
        finite_differences,
        factorial_effects: vec![],
        categorical_transitions,
        robustness_regions,
        clock_findings,
        unsupported_conclusions: vec![
            "Sensitivity is not historical probability.".into(),
            "Observed robustness does not imply global robustness outside the evaluated design."
                .into(),
            "A simulated outcome is not evidence that its generating scenario occurred.".into(),
        ],
        digest: None,
    };
    report.digest = Some(report.compute_digest()?);
    Ok(report)
}

pub fn attach_factorial_effect(
    report: &mut SensitivityReport,
    effect: FactorialEffect,
) -> Result<()> {
    report.factorial_effects.push(effect);
    report.digest = Some(report.compute_digest()?);
    Ok(())
}
