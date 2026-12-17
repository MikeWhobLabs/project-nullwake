//! Deterministic thermal-energy accounting for passive reference objects (M5D).
//!
//! Lumped-capacitance model: well-mixed uniform temperature, no internal gradients.
//! Not a human-body, survival, or clothing model.
//!
//! Sign convention: positive heat flow = energy **entering** the object (J).
//! Internal energy relative to 0 K: `U = m c T` so `ΔU = m c ΔT`.

use serde::{Deserialize, Serialize};

use crate::environment::EnvironmentState;
use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::provenance::Provenance;
use crate::space::Position2;
use crate::units::Kelvin;

pub const THERMAL_SCHEMA_VERSION: &str = "1.0.0";
/// Stefan–Boltzmann constant (W/(m²·K⁴)), CODATA 2018.
pub const STEFAN_BOLTZMANN: f64 = 5.670_374_419e-8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThermalObjectConfig {
    pub schema_version: String,
    pub object_id: String,
    pub x_m: f64,
    pub y_m: f64,
    /// Initial temperature in degrees Celsius (converted to kelvin).
    pub initial_temperature_c: f64,
    pub mass_kg: f64,
    pub specific_heat_j_per_kg_k: f64,
    #[serde(default)]
    pub convection: ConvectionConfig,
    #[serde(default)]
    pub conduction: ConductionConfig,
    #[serde(default)]
    pub radiation: RadiationConfig,
    #[serde(default)]
    pub integration: ThermalIntegrationConfig,
    pub provenance: Provenance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConvectionConfig {
    #[serde(default)]
    pub enabled: bool,
    /// Constant h (W/(m²·K)). Not derived from wind in M5D.
    #[serde(default)]
    pub h_w_per_m2_k: f64,
    #[serde(default)]
    pub area_m2: f64,
}

impl Default for ConvectionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            h_w_per_m2_k: 0.0,
            area_m2: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConductionConfig {
    #[serde(default)]
    pub enabled: bool,
    /// Direct conductance W/K. If set with k/A/d, conductance wins when > 0 after validate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conductance_w_per_k: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conductivity_w_per_m_k: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area_m2: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness_m: Option<f64>,
    /// Prescribed contact-reservoir temperature (°C). Not terrain-derived.
    #[serde(default)]
    pub boundary_temperature_c: f64,
}

impl Default for ConductionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            conductance_w_per_k: None,
            conductivity_w_per_m_k: None,
            area_m2: None,
            thickness_m: None,
            boundary_temperature_c: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RadiationConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub emissivity: f64,
    #[serde(default)]
    pub area_m2: f64,
    /// Effective radiative reservoir (°C). Not equated to air temperature.
    #[serde(default)]
    pub radiative_boundary_temperature_c: f64,
}

impl Default for RadiationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            emissivity: 0.0,
            area_m2: 0.0,
            radiative_boundary_temperature_c: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThermalIntegrationConfig {
    #[serde(default = "default_abs_tol_k")]
    pub abs_tol_k: f64,
    #[serde(default = "default_rel_tol")]
    pub rel_tol: f64,
    #[serde(default = "default_max_substeps")]
    pub max_substeps: u32,
    /// Energy residual absolute tolerance (J).
    #[serde(default = "default_energy_abs_tol_j")]
    pub energy_abs_tol_j: f64,
}

fn default_abs_tol_k() -> f64 {
    1e-9
}
fn default_rel_tol() -> f64 {
    1e-9
}
fn default_max_substeps() -> u32 {
    10_000
}
fn default_energy_abs_tol_j() -> f64 {
    1e-6
}

impl Default for ThermalIntegrationConfig {
    fn default() -> Self {
        Self {
            abs_tol_k: default_abs_tol_k(),
            rel_tol: default_rel_tol(),
            max_substeps: default_max_substeps(),
            energy_abs_tol_j: default_energy_abs_tol_j(),
        }
    }
}

impl ThermalObjectConfig {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != THERMAL_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': unsupported schema_version '{}'",
                self.object_id, self.schema_version
            )));
        }
        if self.object_id.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "thermal object_id must be non-empty".into(),
            ));
        }
        if !self.x_m.is_finite() || !self.y_m.is_finite() {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': position must be finite",
                self.object_id
            )));
        }
        let t0 = Kelvin::from_celsius(self.initial_temperature_c);
        if !t0.value().is_finite() || t0.value() <= 0.0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': initial temperature must be finite and > 0 K",
                self.object_id
            )));
        }
        if !self.mass_kg.is_finite() || self.mass_kg <= 0.0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': mass_kg must be finite and positive",
                self.object_id
            )));
        }
        if !self.specific_heat_j_per_kg_k.is_finite() || self.specific_heat_j_per_kg_k <= 0.0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': specific_heat must be finite and positive",
                self.object_id
            )));
        }
        let c_th = self.mass_kg * self.specific_heat_j_per_kg_k;
        if !c_th.is_finite() || c_th <= 0.0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': thermal capacitance must be finite and positive",
                self.object_id
            )));
        }
        if self.convection.enabled {
            if !self.convection.h_w_per_m2_k.is_finite() || self.convection.h_w_per_m2_k < 0.0 {
                return Err(NullwakeError::Validation(format!(
                    "thermal object '{}': convection h must be finite and non-negative",
                    self.object_id
                )));
            }
            if !self.convection.area_m2.is_finite() || self.convection.area_m2 < 0.0 {
                return Err(NullwakeError::Validation(format!(
                    "thermal object '{}': convection area must be finite and non-negative",
                    self.object_id
                )));
            }
        }
        if self.conduction.enabled {
            let g = self.resolved_conductance()?;
            if !g.is_finite() || g < 0.0 {
                return Err(NullwakeError::Validation(format!(
                    "thermal object '{}': conduction conductance must be finite and non-negative",
                    self.object_id
                )));
            }
            let tb = Kelvin::from_celsius(self.conduction.boundary_temperature_c);
            if !tb.value().is_finite() || tb.value() <= 0.0 {
                return Err(NullwakeError::Validation(format!(
                    "thermal object '{}': conduction boundary T must be finite and > 0 K",
                    self.object_id
                )));
            }
        }
        if self.radiation.enabled {
            if !(0.0..=1.0).contains(&self.radiation.emissivity)
                || !self.radiation.emissivity.is_finite()
            {
                return Err(NullwakeError::Validation(format!(
                    "thermal object '{}': emissivity must be in [0,1]",
                    self.object_id
                )));
            }
            if !self.radiation.area_m2.is_finite() || self.radiation.area_m2 < 0.0 {
                return Err(NullwakeError::Validation(format!(
                    "thermal object '{}': radiation area must be finite and non-negative",
                    self.object_id
                )));
            }
            let tr = Kelvin::from_celsius(self.radiation.radiative_boundary_temperature_c);
            if !tr.value().is_finite() || tr.value() <= 0.0 {
                return Err(NullwakeError::Validation(format!(
                    "thermal object '{}': radiative boundary T must be finite and > 0 K",
                    self.object_id
                )));
            }
        }
        let integ = &self.integration;
        if !integ.abs_tol_k.is_finite() || integ.abs_tol_k <= 0.0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': abs_tol_k must be finite and positive",
                self.object_id
            )));
        }
        if !integ.rel_tol.is_finite() || integ.rel_tol < 0.0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': rel_tol must be finite and non-negative",
                self.object_id
            )));
        }
        if integ.max_substeps == 0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': max_substeps must be positive",
                self.object_id
            )));
        }
        Ok(())
    }

    pub fn thermal_capacitance_j_per_k(&self) -> f64 {
        self.mass_kg * self.specific_heat_j_per_kg_k
    }

    pub fn resolved_conductance(&self) -> Result<f64> {
        if let Some(g) = self.conduction.conductance_w_per_k {
            return Ok(g);
        }
        match (
            self.conduction.conductivity_w_per_m_k,
            self.conduction.area_m2,
            self.conduction.thickness_m,
        ) {
            (Some(k), Some(a), Some(d)) => {
                if !k.is_finite() || k < 0.0 || !a.is_finite() || a < 0.0 {
                    return Err(NullwakeError::Validation(format!(
                        "thermal object '{}': invalid k or area for conduction",
                        self.object_id
                    )));
                }
                if !d.is_finite() || d <= 0.0 {
                    return Err(NullwakeError::Validation(format!(
                        "thermal object '{}': conduction thickness must be finite and positive",
                        self.object_id
                    )));
                }
                Ok(k * a / d)
            }
            _ if self.conduction.enabled => Err(NullwakeError::Validation(format!(
                "thermal object '{}': conduction requires conductance_w_per_k or (k, area, thickness)",
                self.object_id
            ))),
            _ => Ok(0.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThermalObjectState {
    pub schema_version: String,
    pub object_id: String,
    pub position: Position2,
    pub temperature_k: f64,
    pub mass_kg: f64,
    pub specific_heat_j_per_kg_k: f64,
    pub thermal_capacitance_j_per_k: f64,
    pub convection_enabled: bool,
    pub conduction_enabled: bool,
    pub radiation_enabled: bool,
    pub config_digest: String,
    pub provenance: Provenance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThermalLedgerEntry {
    pub schema_version: String,
    pub object_id: String,
    pub sim_unix_seconds_start: i64,
    pub sim_unix_seconds_end: i64,
    pub temperature_start_k: f64,
    pub temperature_end_k: f64,
    pub internal_energy_start_j: f64,
    pub internal_energy_end_j: f64,
    pub q_convection_j: f64,
    pub q_conduction_j: f64,
    pub q_radiation_j: f64,
    pub q_net_j: f64,
    pub energy_balance_residual_j: f64,
    pub integration_method: String,
    pub substeps: u32,
    pub ambient_sample_temperature_k: f64,
    pub ambient_sample_wind_speed_m_s: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abs_err_vs_analytical_k: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThermalWorldState {
    pub schema_version: String,
    pub objects: Vec<ThermalObjectState>,
    pub ledgers: Vec<ThermalLedgerEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_digest: Option<String>,
}

impl ThermalWorldState {
    pub fn empty() -> Self {
        Self {
            schema_version: THERMAL_SCHEMA_VERSION.into(),
            objects: vec![],
            ledgers: vec![],
            state_digest: None,
        }
    }
}

#[derive(Debug, Clone)]
struct ObjectRuntime {
    config: ThermalObjectConfig,
    state: ThermalObjectState,
    conductance_w_per_k: f64,
    ledger_accum: MechanismAccum,
}

#[derive(Debug, Clone, Copy, Default)]
struct MechanismAccum {
    q_conv_j: f64,
    q_cond_j: f64,
    q_rad_j: f64,
}

/// Authoritative thermal world for passive reference objects.
#[derive(Debug, Clone)]
pub struct ThermalWorld {
    objects: Vec<ObjectRuntime>,
    interval_ledgers: Vec<ThermalLedgerEntry>,
    /// Cumulative ledger snapshots at checkpoints / end (interval aggregates).
    pub all_ledgers: Vec<ThermalLedgerEntry>,
}

impl ThermalWorld {
    pub fn from_configs(cfgs: &[ThermalObjectConfig]) -> Result<Self> {
        let mut objects = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for cfg in cfgs {
            cfg.validate()?;
            if !seen.insert(cfg.object_id.clone()) {
                return Err(NullwakeError::Validation(format!(
                    "duplicate thermal object_id '{}'",
                    cfg.object_id
                )));
            }
            let t0 = Kelvin::from_celsius(cfg.initial_temperature_c).value();
            let c_th = cfg.thermal_capacitance_j_per_k();
            let conductance = cfg.resolved_conductance()?;
            let state = ThermalObjectState {
                schema_version: THERMAL_SCHEMA_VERSION.into(),
                object_id: cfg.object_id.clone(),
                position: Position2::new(cfg.x_m, cfg.y_m),
                temperature_k: t0,
                mass_kg: cfg.mass_kg,
                specific_heat_j_per_kg_k: cfg.specific_heat_j_per_kg_k,
                thermal_capacitance_j_per_k: c_th,
                convection_enabled: cfg.convection.enabled,
                conduction_enabled: cfg.conduction.enabled,
                radiation_enabled: cfg.radiation.enabled,
                config_digest: hash_json(cfg)?,
                provenance: cfg.provenance.clone(),
            };
            objects.push(ObjectRuntime {
                config: cfg.clone(),
                state,
                conductance_w_per_k: conductance,
                ledger_accum: MechanismAccum::default(),
            });
        }
        Ok(Self {
            objects,
            interval_ledgers: vec![],
            all_ledgers: vec![],
        })
    }

    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    pub fn object_states(&self) -> Vec<ThermalObjectState> {
        self.objects.iter().map(|o| o.state.clone()).collect()
    }

    pub fn snapshot(&self) -> Result<ThermalWorldState> {
        let objects = self.object_states();
        let ledgers = self.all_ledgers.clone();
        let mut state = ThermalWorldState {
            schema_version: THERMAL_SCHEMA_VERSION.into(),
            objects,
            ledgers,
            state_digest: None,
        };
        state.state_digest = Some(hash_json(&state)?);
        Ok(state)
    }

    /// Integrate over authoritative interval `(from, to]` in simulation seconds.
    ///
    /// Independent of agent event breakpoints: uses thermal substeps only.
    /// On failure, no object temperatures or ledgers from this interval are committed.
    pub fn advance_interval(&mut self, env: &EnvironmentState, from: i64, to: i64) -> Result<()> {
        if to <= from || self.objects.is_empty() {
            return Ok(());
        }
        let dt_total = (to - from) as f64;
        let mut pending = Vec::with_capacity(self.objects.len());
        for obj in &self.objects {
            // Work on a clone so a mid-batch failure leaves authoritative state intact.
            let mut scratch = obj.clone();
            let entry = integrate_object(&mut scratch, env, from, to, dt_total)?;
            pending.push((scratch, entry));
        }
        self.interval_ledgers.clear();
        for (i, (scratch, entry)) in pending.into_iter().enumerate() {
            self.objects[i] = scratch;
            self.interval_ledgers.push(entry.clone());
            self.all_ledgers.push(entry);
        }
        Ok(())
    }

    pub fn latest_interval_ledgers(&self) -> &[ThermalLedgerEntry] {
        &self.interval_ledgers
    }
}

fn internal_energy_j(c_th: f64, t_k: f64) -> f64 {
    c_th * t_k
}

/// Analytical convection: `T(t) = T_air + (T0 - T_air) exp(-t/τ)`, `τ = mc/(hA)`.
pub fn analytical_convection_temperature(
    t0_k: f64,
    t_air_k: f64,
    h: f64,
    area: f64,
    mass: f64,
    c_p: f64,
    t_s: f64,
) -> f64 {
    let ha = h * area;
    if ha == 0.0 {
        return t0_k;
    }
    let tau = (mass * c_p) / ha;
    t_air_k + (t0_k - t_air_k) * (-t_s / tau).exp()
}

pub fn convection_time_constant(h: f64, area: f64, mass: f64, c_p: f64) -> Option<f64> {
    let ha = h * area;
    if ha <= 0.0 {
        return None;
    }
    Some((mass * c_p) / ha)
}

/// Convection-only with continuously linear ambient `T_air(t) = A + B t` (t from 0).
///
/// Exact: `T(t) = A + B(t − 1/k) + (T0 − A + B/k) exp(−k t)`, `k = h A / C > 0`.
pub fn analytical_convection_linear_ambient(
    t0_k: f64,
    a_k: f64,
    b_k_per_s: f64,
    k_per_s: f64,
    t_s: f64,
) -> f64 {
    if k_per_s <= 0.0 {
        return t0_k;
    }
    a_k + b_k_per_s * (t_s - 1.0 / k_per_s)
        + (t0_k - a_k + b_k_per_s / k_per_s) * (-k_per_s * t_s).exp()
}

/// Exact convection under piecewise-constant ambient on each `[n, n+1)`.
///
/// `ambient_at(n)` is the floored weather sample for second `n`. Applies the
/// exponential solution for 1 s on each integer second in `[from, to)`.
pub fn analytical_convection_piecewise_constant(
    mut t_k: f64,
    h: f64,
    area: f64,
    mass: f64,
    c_p: f64,
    from: i64,
    to: i64,
    mut ambient_at: impl FnMut(i64) -> f64,
) -> f64 {
    if to <= from {
        return t_k;
    }
    for sec in from..to {
        let t_air = ambient_at(sec);
        t_k = analytical_convection_temperature(t_k, t_air, h, area, mass, c_p, 1.0);
    }
    t_k
}

/// Combined convection + conduction (radiation off), constant reservoirs.
///
/// `C dT/dt = H (T_air − T) + G (T_b − T)`, `H = h A`, `K = H + G`,
/// `T_eq = (H T_air + G T_b) / K`, `T(t) = T_eq + (T0 − T_eq) exp(−K t / C)`.
pub fn analytical_linear_combined_temperature(
    t0_k: f64,
    t_air_k: f64,
    h: f64,
    area: f64,
    conductance_w_per_k: f64,
    t_boundary_k: f64,
    capacitance_j_per_k: f64,
    t_s: f64,
) -> f64 {
    let h_air = h * area;
    let k = h_air + conductance_w_per_k;
    if k == 0.0 || capacitance_j_per_k <= 0.0 {
        return t0_k;
    }
    let t_eq = (h_air * t_air_k + conductance_w_per_k * t_boundary_k) / k;
    t_eq + (t0_k - t_eq) * (-k * t_s / capacitance_j_per_k).exp()
}

/// Trusted digest over thermal world snapshot (objects + ledgers).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThermalWorldManifest {
    pub schema_version: String,
    pub state_digest: String,
    pub config_digests: Vec<(String, String)>,
}

impl ThermalWorldManifest {
    /// Digest always recomputed over objects+ledgers with `state_digest` cleared —
    /// embedded digests are never trusted as proof of content.
    pub fn from_world_state(state: &ThermalWorldState) -> Result<Self> {
        let mut stripped = state.clone();
        stripped.state_digest = None;
        let digest = hash_json(&stripped)?;
        let config_digests = state
            .objects
            .iter()
            .map(|o| (o.object_id.clone(), o.config_digest.clone()))
            .collect();
        Ok(Self {
            schema_version: THERMAL_SCHEMA_VERSION.into(),
            state_digest: digest,
            config_digests,
        })
    }
}

/// Verify a thermal snapshot payload against a trusted manifest.
///
/// Fails when recorded temperatures/ledgers/configs were tampered — distinct from
/// a live re-run simply producing a different digest under different inputs.
pub fn verify_thermal_world_manifest(
    candidate: &ThermalWorldState,
    trusted: &ThermalWorldManifest,
) -> Result<()> {
    let current = ThermalWorldManifest::from_world_state(candidate)?;
    if current.state_digest != trusted.state_digest {
        return Err(NullwakeError::DecisionReplay(format!(
            "thermal state digest mismatch: {} != trusted {}",
            current.state_digest, trusted.state_digest
        )));
    }
    if current.config_digests != trusted.config_digests {
        return Err(NullwakeError::DecisionReplay(
            "thermal object config digests mismatch trusted manifest".into(),
        ));
    }
    Ok(())
}

/// Map a continuous offset within integration interval `[from, to)` to an integer
/// weather-sample second.
///
/// **Boundary convention (piecewise-constant weather):** the field value sampled
/// at integer second `n` applies on the half-open interval `[n, n+1)`.
/// Continuous time `τ = from + offset` therefore uses `floor(τ)`, clamped to
/// `[from, to − 1]` so an RK4 endpoint at `to` does **not** pull post-transition
/// forcing into the preceding interval. Weather APIs remain `i64`-only (no
/// fractional simulation clock).
pub fn sample_time_floor(from: i64, to: i64, offset_s: f64) -> i64 {
    if to <= from {
        return from;
    }
    let t = from as f64 + offset_s;
    let n = t.floor() as i64;
    n.clamp(from, to - 1)
}

/// Last integer second whose weather applies inside `[from, to)`.
pub fn weather_sample_end_inclusive(from: i64, to: i64) -> i64 {
    if to <= from {
        from
    } else {
        to - 1
    }
}

fn sample_air_k(env: &EnvironmentState, x: f64, y: f64, t: i64) -> Result<(f64, f64)> {
    let s = env.sample_weather(x, y, t).map_err(|e| {
        NullwakeError::Validation(format!("thermal weather sample failed: {}", e.message))
    })?;
    if !s.temperature_k.is_finite() || s.temperature_k <= 0.0 {
        return Err(NullwakeError::Validation(
            "thermal weather sample temperature must be finite and > 0 K".into(),
        ));
    }
    Ok((s.temperature_k, s.wind_speed_m_s))
}

struct InstantRates {
    p_conv: f64,
    p_cond: f64,
    p_rad: f64,
}

fn heat_rates(obj: &ObjectRuntime, t_obj: f64, t_air: f64) -> Result<InstantRates> {
    if !t_obj.is_finite() || t_obj <= 0.0 {
        return Err(NullwakeError::Validation(format!(
            "thermal object '{}': non-positive object temperature",
            obj.state.object_id
        )));
    }
    let mut p_conv = 0.0;
    if obj.config.convection.enabled {
        let h = obj.config.convection.h_w_per_m2_k;
        let a = obj.config.convection.area_m2;
        p_conv = h * a * (t_air - t_obj);
    }
    let mut p_cond = 0.0;
    if obj.config.conduction.enabled {
        let t_b = Kelvin::from_celsius(obj.config.conduction.boundary_temperature_c).value();
        p_cond = obj.conductance_w_per_k * (t_b - t_obj);
    }
    let mut p_rad = 0.0;
    if obj.config.radiation.enabled {
        let eps = obj.config.radiation.emissivity;
        let a = obj.config.radiation.area_m2;
        let t_r =
            Kelvin::from_celsius(obj.config.radiation.radiative_boundary_temperature_c).value();
        // Guard overflow on T^4 for absurd temperatures.
        if t_obj > 1.0e6 || t_r > 1.0e6 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': radiation temperature overflow",
                obj.state.object_id
            )));
        }
        p_rad = eps * STEFAN_BOLTZMANN * a * (t_r.powi(4) - t_obj.powi(4));
    }
    for (name, p) in [("conv", p_conv), ("cond", p_cond), ("rad", p_rad)] {
        if !p.is_finite() {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': nonfinite {name} power",
                obj.state.object_id
            )));
        }
    }
    Ok(InstantRates {
        p_conv,
        p_cond,
        p_rad,
    })
}

fn net_power(r: &InstantRates) -> f64 {
    r.p_conv + r.p_cond + r.p_rad
}

fn convection_only_constant_ambient(obj: &ObjectRuntime) -> bool {
    obj.config.convection.enabled && !obj.config.conduction.enabled && !obj.config.radiation.enabled
}

fn conduction_only(obj: &ObjectRuntime) -> bool {
    obj.config.conduction.enabled && !obj.config.convection.enabled && !obj.config.radiation.enabled
}

fn conv_and_cond_no_radiation(obj: &ObjectRuntime) -> bool {
    obj.config.convection.enabled && obj.config.conduction.enabled && !obj.config.radiation.enabled
}

/// Exact mechanism transfers for constant-reservoir linear conv+cond.
///
/// `Q_conv = H ∫(T_air−T) dt`, `Q_cond = G ∫(T_b−T) dt` with closed-form `T(t)`.
/// Identically `Q_conv + Q_cond = C (T_end − T0)`.
pub fn analytical_linear_combined_transfers(
    t0_k: f64,
    t_air_k: f64,
    h: f64,
    area: f64,
    conductance_w_per_k: f64,
    t_boundary_k: f64,
    capacitance_j_per_k: f64,
    t_s: f64,
) -> (f64, f64, f64) {
    let t_end = analytical_linear_combined_temperature(
        t0_k,
        t_air_k,
        h,
        area,
        conductance_w_per_k,
        t_boundary_k,
        capacitance_j_per_k,
        t_s,
    );
    let h_air = h * area;
    let k = h_air + conductance_w_per_k;
    if k == 0.0 || capacitance_j_per_k <= 0.0 || t_s == 0.0 {
        return (0.0, 0.0, t_end);
    }
    let t_eq = (h_air * t_air_k + conductance_w_per_k * t_boundary_k) / k;
    let exp_term = (-k * t_s / capacitance_j_per_k).exp();
    // ∫(T_res − T)dt = (T_res − T_eq)t − (C/K)(T0 − T_eq)(1 − exp(−Kt/C))
    let transient = (capacitance_j_per_k / k) * (t0_k - t_eq) * (1.0 - exp_term);
    let q_conv = h_air * ((t_air_k - t_eq) * t_s - transient);
    let q_cond = conductance_w_per_k * ((t_boundary_k - t_eq) * t_s - transient);
    (q_conv, q_cond, t_end)
}

fn integrate_object(
    obj: &mut ObjectRuntime,
    env: &EnvironmentState,
    from: i64,
    to: i64,
    dt_total: f64,
) -> Result<ThermalLedgerEntry> {
    let t_start = obj.state.temperature_k;
    let c_th = obj.state.thermal_capacitance_j_per_k;
    let u_start = internal_energy_j(c_th, t_start);
    let (t_air_start, wind_start) =
        sample_air_k(env, obj.state.position.x_m, obj.state.position.y_m, from)?;

    // Zero-transfer: all mechanisms disabled or coefficients yield zero.
    let inactive = !obj.config.convection.enabled
        && !obj.config.conduction.enabled
        && !obj.config.radiation.enabled;
    if inactive || dt_total == 0.0 {
        return Ok(ledger_entry(
            obj,
            from,
            to,
            t_start,
            t_start,
            u_start,
            u_start,
            0.0,
            0.0,
            0.0,
            0.0,
            "hold",
            0,
            t_air_start,
            wind_start,
            None,
        ));
    }

    // Ambient on `[from, to)` uses samples `from .. to-1` (half-open convention).
    let t_last = weather_sample_end_inclusive(from, to);
    let (t_air_last, _) =
        sample_air_k(env, obj.state.position.x_m, obj.state.position.y_m, t_last)?;
    let ambient_constant = (t_air_start - t_air_last).abs() <= 1e-15;

    // Convection-only: exact exponential (constant) or per-second piecewise exact.
    if convection_only_constant_ambient(obj) {
        let h = obj.config.convection.h_w_per_m2_k;
        let a = obj.config.convection.area_m2;
        let mass = obj.state.mass_kg;
        let cp = obj.state.specific_heat_j_per_kg_k;
        let (t_end, q_conv, method, substeps) = if ambient_constant {
            let t_end =
                analytical_convection_temperature(t_start, t_air_start, h, a, mass, cp, dt_total);
            (
                t_end,
                c_th * (t_end - t_start),
                "exact_exponential_convection",
                1u32,
            )
        } else {
            let mut t = t_start;
            let mut q = 0.0;
            let mut n = 0u32;
            for sec in from..to {
                let (t_air, _) =
                    sample_air_k(env, obj.state.position.x_m, obj.state.position.y_m, sec)?;
                let t_next = analytical_convection_temperature(t, t_air, h, a, mass, cp, 1.0);
                if !t_next.is_finite() || t_next <= 0.0 {
                    return Err(NullwakeError::Validation(format!(
                        "thermal object '{}': piecewise convection produced invalid temperature",
                        obj.state.object_id
                    )));
                }
                q += c_th * (t_next - t);
                t = t_next;
                n += 1;
            }
            (t, q, "exact_exponential_convection_piecewise", n)
        };
        if !t_end.is_finite() || t_end <= 0.0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': analytical update produced invalid temperature",
                obj.state.object_id
            )));
        }
        if !q_conv.is_finite() {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': convection transfer nonfinite",
                obj.state.object_id
            )));
        }
        obj.state.temperature_k = t_end;
        obj.ledger_accum.q_conv_j += q_conv;
        let u_end = internal_energy_j(c_th, t_end);
        let residual = (u_end - u_start) - q_conv;
        return Ok(ledger_entry(
            obj,
            from,
            to,
            t_start,
            t_end,
            u_start,
            u_end,
            q_conv,
            0.0,
            0.0,
            residual,
            method,
            substeps,
            t_air_start,
            wind_start,
            Some(0.0),
        ));
    }

    if conduction_only(obj) {
        let t_b = Kelvin::from_celsius(obj.config.conduction.boundary_temperature_c).value();
        let g = obj.conductance_w_per_k;
        let t_end = if g == 0.0 {
            t_start
        } else {
            let tau = c_th / g;
            t_b + (t_start - t_b) * (-dt_total / tau).exp()
        };
        if !t_end.is_finite() || t_end <= 0.0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': conduction update produced invalid temperature",
                obj.state.object_id
            )));
        }
        let q_cond = c_th * (t_end - t_start);
        obj.state.temperature_k = t_end;
        obj.ledger_accum.q_cond_j += q_cond;
        let u_end = internal_energy_j(c_th, t_end);
        let residual = (u_end - u_start) - q_cond;
        return Ok(ledger_entry(
            obj,
            from,
            to,
            t_start,
            t_end,
            u_start,
            u_end,
            0.0,
            q_cond,
            0.0,
            residual,
            "exact_exponential_conduction",
            1,
            t_air_start,
            wind_start,
            Some(0.0),
        ));
    }

    // Exact combined convection + conduction (radiation off), constant ambient.
    if conv_and_cond_no_radiation(obj) && ambient_constant {
        let h = obj.config.convection.h_w_per_m2_k;
        let a = obj.config.convection.area_m2;
        let g = obj.conductance_w_per_k;
        let t_b = Kelvin::from_celsius(obj.config.conduction.boundary_temperature_c).value();
        let (q_conv, q_cond, t_end) = analytical_linear_combined_transfers(
            t_start,
            t_air_start,
            h,
            a,
            g,
            t_b,
            c_th,
            dt_total,
        );
        if !t_end.is_finite() || t_end <= 0.0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': combined linear update produced invalid temperature",
                obj.state.object_id
            )));
        }
        if !q_conv.is_finite() || !q_cond.is_finite() {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': combined linear transfers nonfinite",
                obj.state.object_id
            )));
        }
        obj.state.temperature_k = t_end;
        obj.ledger_accum.q_conv_j += q_conv;
        obj.ledger_accum.q_cond_j += q_cond;
        let u_end = internal_energy_j(c_th, t_end);
        let residual = (u_end - u_start) - (q_conv + q_cond);
        return Ok(ledger_entry(
            obj,
            from,
            to,
            t_start,
            t_end,
            u_start,
            u_end,
            q_conv,
            q_cond,
            0.0,
            residual,
            "exact_exponential_combined_linear",
            1,
            t_air_start,
            wind_start,
            Some(0.0),
        ));
    }

    // RK4 with fixed substeps. Ambient at each classical stage uses
    // `sample_time_floor` — documented integer-second weather approximation
    // (no fractional simulation clock).
    let n = obj
        .config
        .integration
        .max_substeps
        .min(((dt_total * 10.0).ceil() as u32).max(1));
    let n = n.max(1).min(obj.config.integration.max_substeps);
    let dt = dt_total / n as f64;
    let mut t = t_start;
    let mut q_conv = 0.0;
    let mut q_cond = 0.0;
    let mut q_rad = 0.0;
    let x = obj.state.position.x_m;
    let y = obj.state.position.y_m;

    for step in 0..n {
        let base = step as f64 * dt;
        let air_at = |frac: f64| -> Result<f64> {
            let t_abs = sample_time_floor(from, to, base + frac * dt);
            Ok(sample_air_k(env, x, y, t_abs)?.0)
        };
        let t_air1 = air_at(0.0)?;
        let t_air2 = air_at(0.5)?;
        let t_air3 = air_at(0.5)?;
        let t_air4 = air_at(1.0)?;

        let rates = |temp: f64, t_air: f64| -> Result<(f64, InstantRates)> {
            let r = heat_rates(obj, temp, t_air)?;
            Ok((net_power(&r) / c_th, r))
        };

        let (k1, r1) = rates(t, t_air1)?;
        let (k2, r2) = rates(t + 0.5 * dt * k1, t_air2)?;
        let (k3, r3) = rates(t + 0.5 * dt * k2, t_air3)?;
        let (k4, r4) = rates(t + dt * k3, t_air4)?;
        let t_next = t + (dt / 6.0) * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
        if !t_next.is_finite() || t_next <= 0.0 {
            return Err(NullwakeError::Validation(format!(
                "thermal object '{}': RK4 produced invalid temperature",
                obj.state.object_id
            )));
        }
        // Mechanism energies use the same RK4 weights as the temperature update
        // (no double-counting across stages).
        q_conv += (dt / 6.0) * (r1.p_conv + 2.0 * r2.p_conv + 2.0 * r3.p_conv + r4.p_conv);
        q_cond += (dt / 6.0) * (r1.p_cond + 2.0 * r2.p_cond + 2.0 * r3.p_cond + r4.p_cond);
        q_rad += (dt / 6.0) * (r1.p_rad + 2.0 * r2.p_rad + 2.0 * r3.p_rad + r4.p_rad);
        t = t_next;
    }

    obj.state.temperature_k = t;
    obj.ledger_accum.q_conv_j += q_conv;
    obj.ledger_accum.q_cond_j += q_cond;
    obj.ledger_accum.q_rad_j += q_rad;
    let u_end = internal_energy_j(c_th, t);
    let q_net = q_conv + q_cond + q_rad;
    let residual = (u_end - u_start) - q_net;

    let abs_err = if convection_only_constant_ambient(obj) && ambient_constant {
        let analyt = analytical_convection_temperature(
            t_start,
            t_air_start,
            obj.config.convection.h_w_per_m2_k,
            obj.config.convection.area_m2,
            obj.state.mass_kg,
            obj.state.specific_heat_j_per_kg_k,
            dt_total,
        );
        Some((t - analyt).abs())
    } else if conv_and_cond_no_radiation(obj) && ambient_constant {
        let analyt = analytical_linear_combined_temperature(
            t_start,
            t_air_start,
            obj.config.convection.h_w_per_m2_k,
            obj.config.convection.area_m2,
            obj.conductance_w_per_k,
            Kelvin::from_celsius(obj.config.conduction.boundary_temperature_c).value(),
            c_th,
            dt_total,
        );
        Some((t - analyt).abs())
    } else {
        None
    };

    Ok(ledger_entry(
        obj,
        from,
        to,
        t_start,
        t,
        u_start,
        u_end,
        q_conv,
        q_cond,
        q_rad,
        residual,
        "rk4_fixed_substeps",
        n,
        t_air_start,
        wind_start,
        abs_err,
    ))
}

fn ledger_entry(
    obj: &ObjectRuntime,
    from: i64,
    to: i64,
    t_start: f64,
    t_end: f64,
    u_start: f64,
    u_end: f64,
    q_conv: f64,
    q_cond: f64,
    q_rad: f64,
    residual: f64,
    method: &str,
    substeps: u32,
    t_air: f64,
    wind: f64,
    abs_err: Option<f64>,
) -> ThermalLedgerEntry {
    ThermalLedgerEntry {
        schema_version: THERMAL_SCHEMA_VERSION.into(),
        object_id: obj.state.object_id.clone(),
        sim_unix_seconds_start: from,
        sim_unix_seconds_end: to,
        temperature_start_k: t_start,
        temperature_end_k: t_end,
        internal_energy_start_j: u_start,
        internal_energy_end_j: u_end,
        q_convection_j: q_conv,
        q_conduction_j: q_cond,
        q_radiation_j: q_rad,
        q_net_j: q_conv + q_cond + q_rad,
        energy_balance_residual_j: residual,
        integration_method: method.into(),
        substeps,
        ambient_sample_temperature_k: t_air,
        ambient_sample_wind_speed_m_s: wind,
        abs_err_vs_analytical_k: abs_err,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provenance::Provenance;

    fn conv_cfg(
        t0_c: f64,
        _t_air_c: f64,
        h: f64,
        area: f64,
        mass: f64,
        cp: f64,
    ) -> ThermalObjectConfig {
        ThermalObjectConfig {
            schema_version: THERMAL_SCHEMA_VERSION.into(),
            object_id: "o1".into(),
            x_m: 0.0,
            y_m: 0.0,
            initial_temperature_c: t0_c,
            mass_kg: mass,
            specific_heat_j_per_kg_k: cp,
            convection: ConvectionConfig {
                enabled: true,
                h_w_per_m2_k: h,
                area_m2: area,
            },
            conduction: ConductionConfig::default(),
            radiation: RadiationConfig::default(),
            integration: ThermalIntegrationConfig::default(),
            provenance: Provenance::synthetic("unit; not physiology"),
        }
    }

    #[test]
    fn analytical_cooling_formula() {
        let t0 = 300.0;
        let t_air = 270.0;
        let t = analytical_convection_temperature(t0, t_air, 10.0, 1.0, 1.0, 900.0, 100.0);
        let tau = 900.0 / 10.0;
        let expect = t_air + (t0 - t_air) * (-100.0_f64 / tau).exp();
        assert!((t - expect).abs() < 1e-12);
    }

    #[test]
    fn analytical_combined_limits_and_energy() {
        let t0 = 293.15;
        let t_air = 263.15;
        let t_b = 273.15;
        let c = 900.0;
        let h = 10.0;
        let a = 1.0;
        let g = 5.0;
        let dt = 120.0;
        // Zero conductance → pure convection.
        let t_no_g = analytical_linear_combined_temperature(t0, t_air, h, a, 0.0, t_b, c, dt);
        let t_conv = analytical_convection_temperature(t0, t_air, h, a, 1.0, 900.0, dt);
        assert!((t_no_g - t_conv).abs() < 1e-12);
        // Zero convection → pure conduction.
        let t_no_h = analytical_linear_combined_temperature(t0, t_air, 0.0, a, g, t_b, c, dt);
        let tau = c / g;
        let t_cond = t_b + (t0 - t_b) * (-dt / tau).exp();
        assert!((t_no_h - t_cond).abs() < 1e-12);
        let (q_conv, q_cond, t_end) =
            analytical_linear_combined_transfers(t0, t_air, h, a, g, t_b, c, dt);
        assert!((q_conv + q_cond - c * (t_end - t0)).abs() < 1e-9);
        assert_eq!(sample_time_floor(100, 110, 0.0), 100);
        assert_eq!(sample_time_floor(100, 110, 4.9), 104);
        assert_eq!(sample_time_floor(100, 110, 9.9), 109);
        // Endpoint at `to` must not sample post-transition second `to`.
        assert_eq!(sample_time_floor(100, 110, 10.0), 109);
        assert_eq!(weather_sample_end_inclusive(100, 110), 109);
        let k = 10.0 / 900.0;
        let cont = analytical_convection_linear_ambient(293.15, 263.15, 0.01, k, 100.0);
        assert!(cont.is_finite() && cont > 0.0);
        let piece =
            analytical_convection_piecewise_constant(293.15, 10.0, 1.0, 1.0, 900.0, 0, 3, |s| {
                263.15 + 0.01 * s as f64
            });
        let manual = {
            let mut t = 293.15;
            for s in 0..3 {
                t = analytical_convection_temperature(
                    t,
                    263.15 + 0.01 * s as f64,
                    10.0,
                    1.0,
                    1.0,
                    900.0,
                    1.0,
                );
            }
            t
        };
        assert!((piece - manual).abs() < 1e-12);
    }

    #[test]
    fn rejects_zero_mass() {
        let mut c = conv_cfg(20.0, 0.0, 10.0, 1.0, 1.0, 900.0);
        c.mass_kg = 0.0;
        assert!(c.validate().is_err());
    }

    #[test]
    fn rejects_bad_emissivity() {
        let mut c = conv_cfg(20.0, 0.0, 10.0, 1.0, 1.0, 900.0);
        c.radiation = RadiationConfig {
            enabled: true,
            emissivity: 1.5,
            area_m2: 1.0,
            radiative_boundary_temperature_c: -20.0,
        };
        assert!(c.validate().is_err());
    }
}
