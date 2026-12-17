//! M5E integrated environmental validation helpers.
//!
//! Composition over the existing engine — not a second simulator.
//! Tracks numerical-error budgets and coupling non-effects for auditability.

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::hashutil::hash_json;
use crate::output::SimulationResult;
use crate::thermal::{
    analytical_convection_linear_ambient, analytical_convection_piecewise_constant,
    analytical_convection_temperature,
};
use crate::units::Kelvin;

pub const M5E_ERROR_BUDGET_SCHEMA: &str = "1.0.0";

/// One approximation source in the integrated numerical-error budget.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorBudgetEntry {
    pub source: String,
    pub physical_quantity: String,
    pub units: String,
    pub reference_method: String,
    pub numerical_method: String,
    pub configured_tolerance: Option<f64>,
    pub observed_error: f64,
    pub resolution_sensitivity_note: String,
    pub bound_kind: ErrorBoundKind,
    pub can_affect_subsystems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorBoundKind {
    Analytical,
    NumericalEstimate,
    ObservedOnly,
}

/// Machine-readable numerical-error budget for an integrated experiment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NumericalErrorBudget {
    pub schema_version: String,
    pub experiment_id: String,
    pub notes: Vec<String>,
    pub entries: Vec<ErrorBudgetEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl NumericalErrorBudget {
    pub fn new(experiment_id: impl Into<String>) -> Self {
        Self {
            schema_version: M5E_ERROR_BUDGET_SCHEMA.into(),
            experiment_id: experiment_id.into(),
            notes: vec![
                "Do not sum entries with incompatible units into a global bound.".into(),
                "Errors are not assumed independent.".into(),
                "Synthetic environment; not measured geography.".into(),
            ],
            entries: vec![],
            digest: None,
        }
    }

    pub fn push(&mut self, e: ErrorBudgetEntry) {
        self.entries.push(e);
    }

    pub fn finalize(mut self) -> Result<Self> {
        self.digest = None;
        let d = hash_json(&self)?;
        self.digest = Some(d);
        Ok(self)
    }
}

/// Explicit coupling matrix (testable non-effects live in gates).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CouplingBoundaries {
    pub coupled: Vec<String>,
    pub independent: Vec<String>,
}

pub fn coupling_boundaries() -> CouplingBoundaries {
    CouplingBoundaries {
        coupled: [
            "terrain geometry → terrain_surface travel distance and timing",
            "weather temperature → passive thermal-object evolution",
            "configured conductive/radiative reservoirs → thermal objects",
            "agent decisions → movement and resource events",
            "authoritative simulation time → all processes",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
        independent: [
            "ambient temperature ↛ agent speed",
            "wind ↛ movement",
            "agent movement ↛ thermal-object position",
            "thermal-object temperature ↛ agents",
            "terrain slope ↛ metabolism",
            "terrain geometry ↛ automatic wind/air temperature",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
    }
}

/// Documented engine event-order contract (actual, not illustrative).
pub fn authoritative_event_order() -> &'static [&'static str] {
    &[
        "major clock step_forward → interval (from, to]",
        "environment.advance_to_clock (display ambient; weather field immutable)",
        "thermal.advance_interval once over (from, to] — independent of agent breakpoints",
        "agent physics segments between breakpoints inside (from, to]",
        "apply pending actions / walk-wait completions at breakpoint T",
        "message delivery due at T; schedule recipient decisions",
        "completion-triggered decision schedule updates",
        "immutable pre-decision snapshot (peers, inbox, resources, local ambient)",
        "agent decisions ascending agent_id; inject proposals",
        "apply physical injections; flush message outbox; resolve resource batch",
        "resolver/env snapshot + periodic checkpoints",
        "finalize incomplete actions; bus undelivered-at-end; conservation assert",
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThermalForcingComparison {
    pub continuous_linear_ambient_k: f64,
    pub piecewise_floored_exact_k: f64,
    pub engine_final_k: f64,
    pub err_engine_vs_piecewise_k: f64,
    pub err_piecewise_vs_continuous_k: f64,
    pub err_engine_vs_continuous_k: f64,
}

/// Compare continuous linear ambient, floored piecewise exact, and engine result.
pub fn compare_convection_forcing_refs(
    t0_c: f64,
    a_c: f64,
    b_k_per_s: f64,
    h: f64,
    area: f64,
    mass: f64,
    cp: f64,
    duration_s: i64,
    engine_final_k: f64,
) -> ThermalForcingComparison {
    let t0 = Kelvin::from_celsius(t0_c).value();
    let a = Kelvin::from_celsius(a_c).value();
    let k = (h * area) / (mass * cp);
    let continuous = analytical_convection_linear_ambient(t0, a, b_k_per_s, k, duration_s as f64);
    let piecewise =
        analytical_convection_piecewise_constant(t0, h, area, mass, cp, 0, duration_s, |s| {
            a + b_k_per_s * s as f64
        });
    ThermalForcingComparison {
        continuous_linear_ambient_k: continuous,
        piecewise_floored_exact_k: piecewise,
        engine_final_k,
        err_engine_vs_piecewise_k: (engine_final_k - piecewise).abs(),
        err_piecewise_vs_continuous_k: (piecewise - continuous).abs(),
        err_engine_vs_continuous_k: (engine_final_k - continuous).abs(),
    }
}

/// Ideal planar travel time vs ceil-scheduled arrival for clock-sensitivity reports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArrivalQuantizationReport {
    pub agent_id: String,
    pub surface_distance_m: f64,
    pub speed_m_s: f64,
    pub ideal_arrival_s: f64,
    pub scheduled_arrival_unix: Option<i64>,
    pub quantization_delay_s: Option<f64>,
    pub clock_quantization_sensitive: bool,
}

pub fn arrival_quantization(
    agent_id: impl Into<String>,
    surface_distance_m: f64,
    speed_m_s: f64,
    scheduled_arrival_unix: Option<i64>,
    start_unix: i64,
) -> ArrivalQuantizationReport {
    let ideal = if speed_m_s > 0.0 {
        surface_distance_m / speed_m_s
    } else {
        f64::INFINITY
    };
    let scheduled = scheduled_arrival_unix;
    let delay = scheduled.map(|t| (t - start_unix) as f64 - ideal);
    let sensitive = delay.map(|d| d > 1e-12).unwrap_or(false);
    ArrivalQuantizationReport {
        agent_id: agent_id.into(),
        surface_distance_m,
        speed_m_s,
        ideal_arrival_s: ideal,
        scheduled_arrival_unix: scheduled,
        quantization_delay_s: delay,
        clock_quantization_sensitive: sensitive,
    }
}

pub fn ledger_max_residual_j(result: &SimulationResult) -> f64 {
    result
        .thermal_ledgers
        .iter()
        .map(|e| e.energy_balance_residual_j.abs())
        .fold(0.0_f64, f64::max)
}

pub fn sum_mechanism_q(result: &SimulationResult) -> (f64, f64, f64, f64) {
    let mut c = 0.0;
    let mut d = 0.0;
    let mut r = 0.0;
    for e in &result.thermal_ledgers {
        c += e.q_convection_j;
        d += e.q_conduction_j;
        r += e.q_radiation_j;
    }
    (c, d, r, c + d + r)
}

/// Constant-ambient convection check still available for integrated controls.
pub fn exact_constant_convection_k(
    t0_c: f64,
    t_air_c: f64,
    h: f64,
    area: f64,
    mass: f64,
    cp: f64,
    t_s: f64,
) -> f64 {
    analytical_convection_temperature(
        Kelvin::from_celsius(t0_c).value(),
        Kelvin::from_celsius(t_air_c).value(),
        h,
        area,
        mass,
        cp,
        t_s,
    )
}
