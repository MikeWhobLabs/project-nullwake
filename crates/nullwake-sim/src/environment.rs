//! Environmental state and prescribed-field evolution.
//!
//! M1–M5A: constant ambient temperature and wind.  
//! M5B: optional independent space–time weather field sampled at `(x,y,t)`.
//! Sampling does not mutate authoritative state. Weather does not affect movement.

use serde::{Deserialize, Serialize};

use crate::config::ExperimentConfig;
use crate::env_fields::{EnvFieldState, EnvSample, EnvSampleError, WeatherFieldConfig};
use crate::provenance::Provenance;
use crate::terrain::TerrainState;
use crate::time::SimClock;
use crate::units::{DegreesFromNorth, Kelvin, MetresPerSecond};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvironmentState {
    pub sim_unix_seconds: i64,
    pub tick: u64,
    /// Baseline / display ambient (legacy constant; also origin sample when weather present).
    pub ambient_temperature_k: Kelvin,
    pub ambient_temperature_c: f64,
    pub wind_speed_m_s: MetresPerSecond,
    pub wind_direction_deg: DegreesFromNorth,
    pub terrain: TerrainState,
    pub environment_provenance: Provenance,
    /// Authoritative weather field when configured. Omitted for legacy hash stability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<EnvFieldState>,
}

impl EnvironmentState {
    pub fn from_config(cfg: &ExperimentConfig, clock: &SimClock) -> crate::error::Result<Self> {
        let terrain = cfg.terrain.instantiate()?;
        let weather = match &cfg.environment.weather {
            Some(w) => Some(w.instantiate()?),
            None => None,
        };
        let ambient_k = cfg.ambient_kelvin();
        let mut env = Self {
            sim_unix_seconds: clock.now.unix_seconds,
            tick: clock.tick,
            ambient_temperature_k: ambient_k,
            ambient_temperature_c: ambient_k.to_celsius(),
            wind_speed_m_s: cfg.wind_speed(),
            wind_direction_deg: cfg.wind_direction(),
            terrain,
            environment_provenance: cfg.environment.provenance.clone(),
            weather,
        };
        env.refresh_ambient_from_field(0.0, 0.0, clock.now.unix_seconds);
        Ok(env)
    }

    /// Advance environmental clock. Weather field definition is immutable.
    pub fn advance_to_clock(&mut self, clock: &SimClock) {
        self.sim_unix_seconds = clock.now.unix_seconds;
        self.tick = clock.tick;
        self.refresh_ambient_from_field(0.0, 0.0, clock.now.unix_seconds);
    }

    /// Update display ambient scalars from weather at `(x,y,t)` when a field exists.
    /// Legacy (no field): leaves configured constants unchanged.
    fn refresh_ambient_from_field(&mut self, x_m: f64, y_m: f64, t: i64) {
        if let Some(field) = &self.weather {
            if let Ok(s) = field.sample(x_m, y_m, t) {
                self.apply_sample_scalars(&s);
            }
        }
    }

    fn apply_sample_scalars(&mut self, s: &EnvSample) {
        self.ambient_temperature_k = Kelvin(s.temperature_k);
        self.ambient_temperature_c = s.temperature_c();
        self.wind_speed_m_s = MetresPerSecond(s.wind_speed_m_s);
        self.wind_direction_deg =
            DegreesFromNorth(s.wind_direction_deg.unwrap_or(0.0)).normalized();
    }

    /// Sample weather at position and time. Independent of agent execution order.
    pub fn sample_weather(
        &self,
        x_m: f64,
        y_m: f64,
        sim_unix_seconds: i64,
    ) -> std::result::Result<EnvSample, EnvSampleError> {
        if let Some(field) = &self.weather {
            return field.sample(x_m, y_m, sim_unix_seconds);
        }
        // Implicit constant field from current ambient scalars.
        let cfg = WeatherFieldConfig::from_legacy_ambient(
            self.ambient_temperature_c,
            self.wind_speed_m_s.value(),
            self.wind_direction_deg.value(),
            self.environment_provenance.clone(),
        );
        match cfg.and_then(|c| c.instantiate()) {
            Ok(field) => field.sample(x_m, y_m, sim_unix_seconds),
            Err(e) => Err(EnvSampleError {
                kind: crate::env_fields::EnvSampleErrorKind::NonFiniteResult,
                message: e.to_string(),
                x_m,
                y_m,
                sim_unix_seconds,
            }),
        }
    }

    /// Local ambient scalars for an agent observation at `(x,y,t)`.
    pub fn local_ambient(&self, x_m: f64, y_m: f64, sim_unix_seconds: i64) -> (f64, f64, f64) {
        match self.sample_weather(x_m, y_m, sim_unix_seconds) {
            Ok(s) => (
                s.temperature_c(),
                s.wind_speed_m_s,
                s.wind_direction_deg.unwrap_or(0.0),
            ),
            Err(_) => (
                self.ambient_temperature_c,
                self.wind_speed_m_s.value(),
                self.wind_direction_deg.value(),
            ),
        }
    }
}
