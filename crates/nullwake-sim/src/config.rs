//! Experiment configuration contract (schema versioned).

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::action::{validate_action_kind, ActionKind, ScriptedAction};
use crate::env_fields::WeatherFieldConfig;
use crate::error::{NullwakeError, Result};
use crate::provenance::Provenance;
use crate::space::{DomainBounds, Position2};
use crate::surface_path::{MovementMode, SurfaceIntegrationParams};
use crate::terrain::TerrainConfig;
use crate::thermal::ThermalObjectConfig;
use crate::time::{SimDuration, SimInstant};
use crate::units::{DegreesFromNorth, Kelvin, MetresPerSecond};

pub const CONFIG_SCHEMA_VERSION: &str = "1.0.0";
pub const ENGINE_NAME: &str = "nullwake-sim";
/// M4A scalability ceiling (not a social-interaction permit).
pub const MAX_AGENTS: usize = 9;

/// Immutable experiment configuration.
///
/// Optional `agents` preserves M1 environment-only configs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExperimentConfig {
    pub schema_version: String,
    pub experiment_id: String,
    /// Declared before nested tables so hand-written TOML remains reliable.
    #[serde(default)]
    pub assumptions: Vec<String>,
    /// When one agent's policy fails: `abort_experiment` (default) or `isolate_agent`.
    #[serde(default = "default_on_agent_policy_failure")]
    pub on_agent_policy_failure: String,
    pub engine: EngineRef,
    pub simulation: SimulationParams,
    pub environment: EnvironmentParams,
    pub terrain: TerrainConfig,
    #[serde(default)]
    pub agents: Vec<AgentConfig>,
    /// Experiment-wide communication defaults (M4B).
    #[serde(default)]
    pub communication: CommunicationConfig,
    /// Shared physical resources (M4C). Empty preserves M0–M4B configs.
    #[serde(default)]
    pub resources: Vec<ResourceConfig>,
    /// Passive thermal reference objects (M5D). Empty preserves legacy hashes.
    #[serde(default)]
    pub thermal_objects: Vec<ThermalObjectConfig>,
    #[serde(default)]
    pub metadata: ExperimentMetadata,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceConfig {
    pub resource_id: String,
    /// M4C: `supply_cache` only.
    pub resource_type: String,
    pub x_m: f64,
    pub y_m: f64,
    pub initial_quantity: u64,
    #[serde(default = "default_quantity_unit")]
    pub quantity_unit: String,
    pub interaction_radius_m: f64,
    /// How far agents can observe this resource (defaults to interaction radius).
    #[serde(default)]
    pub observation_radius_m: f64,
}

fn default_quantity_unit() -> String {
    "unit".into()
}

impl ResourceConfig {
    pub fn validate(&self) -> Result<()> {
        if self.resource_id.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "resource_id must be non-empty".into(),
            ));
        }
        if !self.x_m.is_finite() || !self.y_m.is_finite() {
            return Err(NullwakeError::Validation(format!(
                "resource '{}' coordinates must be finite",
                self.resource_id
            )));
        }
        if self.x_m < 0.0 || self.y_m < 0.0 {
            return Err(NullwakeError::Validation(format!(
                "resource '{}' coordinates must be non-negative",
                self.resource_id
            )));
        }
        if !self.interaction_radius_m.is_finite() || self.interaction_radius_m < 0.0 {
            return Err(NullwakeError::Validation(format!(
                "resource '{}' interaction_radius_m must be finite and non-negative",
                self.resource_id
            )));
        }
        if !self.observation_radius_m.is_finite() || self.observation_radius_m < 0.0 {
            return Err(NullwakeError::Validation(format!(
                "resource '{}' observation_radius_m must be finite and non-negative",
                self.resource_id
            )));
        }
        if self.quantity_unit.trim().is_empty() {
            return Err(NullwakeError::Validation(format!(
                "resource '{}' quantity_unit must be non-empty",
                self.resource_id
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommunicationConfig {
    /// Master switch; when false, no agent may send/receive.
    #[serde(default)]
    pub enabled: bool,
    /// Default delivery latency in simulation seconds (>= 0).
    /// Zero still respects the snapshot barrier (effective delivery at send+1).
    #[serde(default)]
    pub default_latency_seconds: i64,
    #[serde(default = "default_max_inbox")]
    pub max_inbox: usize,
    #[serde(default = "default_max_pending")]
    pub max_pending_per_agent: usize,
    #[serde(default = "default_inbox_retention")]
    pub inbox_retention_seconds: i64,
}

impl Default for CommunicationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            default_latency_seconds: 0,
            max_inbox: default_max_inbox(),
            max_pending_per_agent: default_max_pending(),
            inbox_retention_seconds: default_inbox_retention(),
        }
    }
}

fn default_max_inbox() -> usize {
    crate::message::MAX_INBOX_RETENTION
}
fn default_max_pending() -> usize {
    crate::message::MAX_PENDING_PER_AGENT
}
fn default_inbox_retention() -> i64 {
    3600
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentConfig {
    pub agent_id: String,
    pub initial_x_m: f64,
    pub initial_y_m: f64,
    #[serde(default)]
    pub initial_orientation_deg: f64,
    /// Walk speed in metres per second.
    pub walk_speed_m_s: f64,
    #[serde(default)]
    pub script: Vec<ScriptedActionConfig>,
    /// Optional autonomous policy (M3A). Absent → scripted/M2 behavior only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<AgentPolicyConfig>,
    /// Peer sensing (M4B). Idealized synthetic radius — not human visibility.
    #[serde(default)]
    pub sensing: SensingConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensingConfig {
    #[serde(default)]
    pub enabled: bool,
    /// Exact Euclidean radius in metres. Disabled when `enabled` is false.
    #[serde(default)]
    pub radius_m: f64,
}

impl Default for SensingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            radius_m: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AgentPolicyConfig {
    /// Deterministic straight-line goal seeker.
    GoalSeek {
        #[serde(default = "default_policy_id")]
        policy_id: String,
        #[serde(default = "default_policy_version")]
        policy_version: String,
        goal_x_m: f64,
        goal_y_m: f64,
        #[serde(default)]
        goal_tolerance_m: f64,
        /// Absolute sim time of the first decision (may fall between ticks).
        #[serde(default)]
        first_decision_unix_seconds: i64,
        /// When true (default), completing a policy-issued action schedules a
        /// decision at that same physical-completion instant.
        #[serde(default = "default_schedule_on_completion")]
        schedule_decision_on_completion: bool,
        /// Additional absolute decision times (deferred recognition, etc.).
        #[serde(default)]
        extra_decision_unix_seconds: Vec<i64>,
    },
    /// External intelligence via inference adapter (M3B). Mock is CI-safe;
    /// OpenAI-compatible HTTP requires the `live-inference` feature.
    ExternalLlm {
        #[serde(default = "default_llm_policy_id")]
        policy_id: String,
        #[serde(default = "default_policy_version")]
        policy_version: String,
        goal_x_m: f64,
        goal_y_m: f64,
        #[serde(default)]
        goal_tolerance_m: f64,
        #[serde(default)]
        first_decision_unix_seconds: i64,
        #[serde(default = "default_schedule_on_completion")]
        schedule_decision_on_completion: bool,
        #[serde(default)]
        extra_decision_unix_seconds: Vec<i64>,
        provider: LlmProviderConfig,
        /// `abort` (default) or `fallback_no_action`.
        #[serde(default = "default_on_failure")]
        on_failure: String,
        #[serde(default)]
        max_retries: u32,
    },
    /// Knows a location and sends a structured report to a peer (M4B).
    Informant {
        #[serde(default = "default_informant_policy_id")]
        policy_id: String,
        #[serde(default = "default_policy_version")]
        policy_version: String,
        known_x_m: f64,
        known_y_m: f64,
        recipient_id: String,
        #[serde(default)]
        first_decision_unix_seconds: i64,
        #[serde(default = "default_schedule_on_completion")]
        schedule_decision_on_completion: bool,
        #[serde(default)]
        extra_decision_unix_seconds: Vec<i64>,
    },
    /// No configured destination; navigates using inbox location_report (M4B).
    LocationInformed {
        #[serde(default = "default_location_informed_policy_id")]
        policy_id: String,
        #[serde(default = "default_policy_version")]
        policy_version: String,
        #[serde(default)]
        goal_tolerance_m: f64,
        #[serde(default)]
        first_decision_unix_seconds: i64,
        #[serde(default = "default_schedule_on_completion")]
        schedule_decision_on_completion: bool,
        #[serde(default)]
        extra_decision_unix_seconds: Vec<i64>,
    },
    /// Observes a nearby resource and requests a unit (M4C).
    ResourceSeeker {
        #[serde(default = "default_resource_seeker_policy_id")]
        policy_id: String,
        #[serde(default = "default_policy_version")]
        policy_version: String,
        /// Preferred resource; if empty, first visible resource is used.
        #[serde(default)]
        resource_id: String,
        #[serde(default = "default_seek_quantity")]
        quantity: u64,
        #[serde(default)]
        first_decision_unix_seconds: i64,
        #[serde(default = "default_schedule_on_completion")]
        schedule_decision_on_completion: bool,
        #[serde(default)]
        extra_decision_unix_seconds: Vec<i64>,
    },
    /// Finite-state expedition: optional known location, share, navigate, acquire (M4D).
    CacheExpedition {
        #[serde(default = "default_cache_expedition_policy_id")]
        policy_id: String,
        #[serde(default = "default_policy_version")]
        policy_version: String,
        /// Informed agents only; omit for uninformed (no privileged coords).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        known_x_m: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        known_y_m: Option<f64>,
        /// When set and communication enabled, share known location once.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        share_with: Option<String>,
        #[serde(default)]
        resource_id: String,
        #[serde(default = "default_seek_quantity")]
        quantity: u64,
        #[serde(default)]
        goal_tolerance_m: f64,
        #[serde(default = "default_max_acquire_attempts")]
        max_acquire_attempts: u32,
        #[serde(default)]
        first_decision_unix_seconds: i64,
        #[serde(default = "default_schedule_on_completion")]
        schedule_decision_on_completion: bool,
        #[serde(default)]
        extra_decision_unix_seconds: Vec<i64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LlmProviderConfig {
    /// Deterministic mock (CI / experiments 001–005).
    Mock {
        /// `navigate` | `navigate_away` | `malformed` | `timeout` | `unavailable`
        #[serde(default = "default_mock_behavior")]
        behavior: String,
        #[serde(default = "default_timeout_ms")]
        timeout_ms: u64,
        /// Artificial wall-clock delay before successful mock responses (sim time unaffected).
        #[serde(default)]
        latency_ms: u64,
        /// Destination for `navigate_away` (deliberately divergent from goal).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fixed_x_m: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fixed_y_m: Option<f64>,
    },
    /// OpenAI-compatible chat completions endpoint.
    #[serde(rename = "openai_compatible")]
    OpenAiCompatible {
        endpoint: String,
        model: String,
        #[serde(default = "default_timeout_ms")]
        timeout_ms: u64,
        /// Optional env var name holding an API key (never inline secrets).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        api_key_env: Option<String>,
    },
}

fn default_policy_id() -> String {
    "goal_seek".into()
}

fn default_llm_policy_id() -> String {
    "llm_external".into()
}

fn default_informant_policy_id() -> String {
    "informant".into()
}

fn default_location_informed_policy_id() -> String {
    "location_informed".into()
}

fn default_resource_seeker_policy_id() -> String {
    "resource_seeker".into()
}

fn default_seek_quantity() -> u64 {
    1
}

fn default_cache_expedition_policy_id() -> String {
    "cache_expedition".into()
}

fn default_max_acquire_attempts() -> u32 {
    1
}

fn default_policy_version() -> String {
    "1.0.0".into()
}

fn default_schedule_on_completion() -> bool {
    true
}

fn default_on_failure() -> String {
    "abort".into()
}

fn default_mock_behavior() -> String {
    "navigate".into()
}

fn default_timeout_ms() -> u64 {
    5_000
}

fn default_on_agent_policy_failure() -> String {
    "abort_experiment".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptedActionConfig {
    pub action_id: String,
    /// Absolute simulation unix seconds when the action is applied.
    pub at_unix_seconds: i64,
    #[serde(flatten)]
    pub kind: ActionKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineRef {
    pub name: String,
    /// Semantic engine API version this config targets.
    pub api_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ExperimentMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationParams {
    /// Unix epoch seconds (UTC) for simulation start. Not wall-clock.
    pub start_unix_seconds: i64,
    pub duration_seconds: i64,
    pub time_step_seconds: i64,
    pub seed: u64,
    /// Movement distance semantics. Absent → `legacy_planar`.
    #[serde(default)]
    pub movement_mode: MovementMode,
    /// Absolute tolerance for surface-path integration (metres).
    #[serde(default = "default_surface_abs_tol")]
    pub surface_integration_abs_tol: f64,
    /// Relative tolerance for surface-path integration.
    #[serde(default = "default_surface_rel_tol")]
    pub surface_integration_rel_tol: f64,
    /// Maximum integrand evaluations before integration failure.
    #[serde(default = "default_surface_max_evals")]
    pub surface_integration_max_evals: u32,
    /// Maximum adaptive subdivision depth per path segment.
    #[serde(default = "default_surface_max_depth")]
    pub surface_integration_max_depth: u32,
}

fn default_surface_abs_tol() -> f64 {
    1e-9
}
fn default_surface_rel_tol() -> f64 {
    1e-9
}
fn default_surface_max_evals() -> u32 {
    100_000
}
fn default_surface_max_depth() -> u32 {
    48
}

impl SimulationParams {
    /// Construct with legacy planar defaults (tests and fixtures).
    pub fn new(
        start_unix_seconds: i64,
        duration_seconds: i64,
        time_step_seconds: i64,
        seed: u64,
    ) -> Self {
        Self {
            start_unix_seconds,
            duration_seconds,
            time_step_seconds,
            seed,
            movement_mode: MovementMode::LegacyPlanar,
            surface_integration_abs_tol: default_surface_abs_tol(),
            surface_integration_rel_tol: default_surface_rel_tol(),
            surface_integration_max_evals: default_surface_max_evals(),
            surface_integration_max_depth: default_surface_max_depth(),
        }
    }

    pub fn surface_integration_params(&self) -> SurfaceIntegrationParams {
        SurfaceIntegrationParams {
            abs_tol: self.surface_integration_abs_tol,
            rel_tol: self.surface_integration_rel_tol,
            max_evals: self.surface_integration_max_evals,
            max_depth: self.surface_integration_max_depth,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvironmentParams {
    /// Ambient air temperature in degrees Celsius (converted to kelvin internally).
    /// Baseline / legacy constant field when `weather` is absent.
    pub ambient_temperature_c: f64,
    pub wind_speed_m_s: f64,
    /// Meteorological from-direction, degrees clockwise from true north.
    pub wind_direction_deg: f64,
    pub provenance: Provenance,
    /// Optional space–time weather field (M5B). Absent → constant ambient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<WeatherFieldConfig>,
}

impl ExperimentConfig {
    pub fn load_toml(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)?;
        let cfg: Self = toml::from_str(&text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn from_toml_str(text: &str) -> Result<Self> {
        let cfg: Self = toml::from_str(text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn to_toml_string(&self) -> Result<String> {
        toml::to_string_pretty(self).map_err(|e| NullwakeError::Serialize(e.to_string()))
    }

    pub fn save_toml(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.to_toml_string()?)?;
        Ok(())
    }

    pub fn with_seed(mut self, seed: u64) -> Self {
        self.simulation.seed = seed;
        self
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != CONFIG_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported config schema_version '{}'; expected '{}'",
                self.schema_version, CONFIG_SCHEMA_VERSION
            )));
        }
        if self.experiment_id.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "experiment_id must be non-empty".into(),
            ));
        }
        if self.engine.name != ENGINE_NAME {
            return Err(NullwakeError::Validation(format!(
                "unsupported engine name '{}'; expected '{}'",
                self.engine.name, ENGINE_NAME
            )));
        }
        if self.engine.api_version != CONFIG_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported engine api_version '{}'; expected '{}'",
                self.engine.api_version, CONFIG_SCHEMA_VERSION
            )));
        }
        if self.simulation.duration_seconds < 0 {
            return Err(NullwakeError::Validation(
                "duration_seconds must be non-negative".into(),
            ));
        }
        if self.simulation.time_step_seconds <= 0 {
            return Err(NullwakeError::Validation(
                "time_step_seconds must be positive".into(),
            ));
        }
        let integ = self.simulation.surface_integration_params();
        if !integ.abs_tol.is_finite() || integ.abs_tol <= 0.0 {
            return Err(NullwakeError::Validation(
                "surface_integration_abs_tol must be finite and positive".into(),
            ));
        }
        if !integ.rel_tol.is_finite() || integ.rel_tol < 0.0 {
            return Err(NullwakeError::Validation(
                "surface_integration_rel_tol must be finite and non-negative".into(),
            ));
        }
        if integ.max_evals == 0 || integ.max_depth == 0 {
            return Err(NullwakeError::Validation(
                "surface integration max_evals and max_depth must be positive".into(),
            ));
        }

        let t_c = self.environment.ambient_temperature_c;
        if !t_c.is_finite() {
            return Err(NullwakeError::Validation(
                "ambient_temperature_c must be finite".into(),
            ));
        }
        let t_k = Kelvin::from_celsius(t_c);
        // Physical validity: absolute temperature must be positive.
        if t_k.value() <= 0.0 {
            return Err(NullwakeError::Validation(format!(
                "ambient_temperature_c ({t_c}) is at or below absolute zero"
            )));
        }
        // Soft upper bound against nonsense configs (not a climate claim).
        if t_c > 100.0 {
            return Err(NullwakeError::Validation(format!(
                "ambient_temperature_c ({t_c}) exceeds supported M1 range (<= 100 C)"
            )));
        }
        if t_c < -100.0 {
            return Err(NullwakeError::Validation(format!(
                "ambient_temperature_c ({t_c}) is below supported M1 range (>= -100 C)"
            )));
        }

        let wind = self.environment.wind_speed_m_s;
        if !wind.is_finite() || wind < 0.0 {
            return Err(NullwakeError::Validation(
                "wind_speed_m_s must be finite and non-negative".into(),
            ));
        }
        if wind > 200.0 {
            return Err(NullwakeError::Validation(format!(
                "wind_speed_m_s ({wind}) exceeds supported M1 range (<= 200 m/s)"
            )));
        }
        if !self.environment.wind_direction_deg.is_finite() {
            return Err(NullwakeError::Validation(
                "wind_direction_deg must be finite".into(),
            ));
        }
        if let Some(w) = &self.environment.weather {
            w.validate()?;
            if let Some(cr) = &w.coordinate_reference {
                // Must match terrain local Cartesian when both declare a CRS.
                if let Some(tcr) = &self.terrain.coordinate_reference {
                    if cr.coordinate_system_id != tcr.coordinate_system_id {
                        return Err(NullwakeError::Validation(
                            "weather and terrain coordinate_system_id must match".into(),
                        ));
                    }
                }
            }
        }

        if self.communication.default_latency_seconds < 0 {
            return Err(NullwakeError::Validation(
                "communication.default_latency_seconds must be non-negative".into(),
            ));
        }
        if self.communication.max_inbox == 0 || self.communication.max_pending_per_agent == 0 {
            return Err(NullwakeError::Validation(
                "communication inbox/pending capacities must be positive".into(),
            ));
        }

        self.terrain.validate()?;

        let mut resource_ids = std::collections::BTreeSet::new();
        let terrain_state = self.terrain.instantiate()?;
        let domain = DomainBounds::from_terrain(&terrain_state);
        for r in &self.resources {
            r.validate()?;
            if !resource_ids.insert(r.resource_id.clone()) {
                return Err(NullwakeError::Validation(format!(
                    "duplicate resource_id '{}'",
                    r.resource_id
                )));
            }
            let pos = Position2::new(r.x_m, r.y_m);
            if !domain.contains(pos) {
                return Err(NullwakeError::Validation(format!(
                    "resource '{}' position outside terrain domain",
                    r.resource_id
                )));
            }
        }

        let mut thermal_ids = std::collections::BTreeSet::new();
        for t in &self.thermal_objects {
            t.validate()?;
            if !thermal_ids.insert(t.object_id.clone()) {
                return Err(NullwakeError::Validation(format!(
                    "duplicate thermal object_id '{}'",
                    t.object_id
                )));
            }
            let pos = Position2::new(t.x_m, t.y_m);
            if !domain.contains(pos) {
                return Err(NullwakeError::Validation(format!(
                    "thermal object '{}' position outside terrain domain",
                    t.object_id
                )));
            }
        }

        self.validate_agents()?;
        Ok(())
    }

    fn validate_agents(&self) -> Result<()> {
        if self.agents.len() > MAX_AGENTS {
            return Err(NullwakeError::Validation(format!(
                "at most {MAX_AGENTS} agents supported (M4A scalability ceiling)"
            )));
        }
        if self.on_agent_policy_failure != "abort_experiment"
            && self.on_agent_policy_failure != "isolate_agent"
        {
            return Err(NullwakeError::Validation(
                "on_agent_policy_failure must be 'abort_experiment' or 'isolate_agent'".into(),
            ));
        }

        let terrain = self.terrain.instantiate()?;
        let domain = DomainBounds::from_terrain(&terrain);
        let mut agent_ids = std::collections::BTreeSet::new();
        let mut action_ids = std::collections::BTreeSet::new();

        for agent in &self.agents {
            if agent.agent_id.trim().is_empty() {
                return Err(NullwakeError::Validation(
                    "agent_id must be non-empty".into(),
                ));
            }
            if !agent_ids.insert(agent.agent_id.clone()) {
                return Err(NullwakeError::Validation(format!(
                    "duplicate agent_id '{}'",
                    agent.agent_id
                )));
            }
            if !agent.initial_x_m.is_finite() || !agent.initial_y_m.is_finite() {
                return Err(NullwakeError::Validation(format!(
                    "agent '{}' initial position must be finite",
                    agent.agent_id
                )));
            }
            if !agent.initial_orientation_deg.is_finite() {
                return Err(NullwakeError::Validation(format!(
                    "agent '{}' initial_orientation_deg must be finite",
                    agent.agent_id
                )));
            }
            if !agent.walk_speed_m_s.is_finite() || agent.walk_speed_m_s <= 0.0 {
                return Err(NullwakeError::Validation(format!(
                    "agent '{}' walk_speed_m_s must be finite and positive",
                    agent.agent_id
                )));
            }
            let pos = Position2::new(agent.initial_x_m, agent.initial_y_m);
            domain.ensure_contains(pos).map_err(|e| {
                NullwakeError::Validation(format!("agent '{}': {e}", agent.agent_id))
            })?;

            let start = self.simulation.start_unix_seconds;
            let end = start + self.simulation.duration_seconds;
            for action in &agent.script {
                if action.action_id.trim().is_empty() {
                    return Err(NullwakeError::Validation(
                        "action_id must be non-empty".into(),
                    ));
                }
                if !action_ids.insert(action.action_id.clone()) {
                    return Err(NullwakeError::Validation(format!(
                        "duplicate action_id '{}'",
                        action.action_id
                    )));
                }
                if action.at_unix_seconds < start || action.at_unix_seconds > end {
                    return Err(NullwakeError::Validation(format!(
                        "action '{}' at_unix_seconds {} outside simulation window [{start}, {end}]",
                        action.action_id, action.at_unix_seconds
                    )));
                }
                validate_action_kind(&action.kind)?;
            }

            if agent.sensing.enabled {
                if !agent.sensing.radius_m.is_finite() || agent.sensing.radius_m < 0.0 {
                    return Err(NullwakeError::Validation(format!(
                        "agent '{}' sensing.radius_m must be finite and non-negative",
                        agent.agent_id
                    )));
                }
            }

            if let Some(policy) = &agent.policy {
                match policy {
                    AgentPolicyConfig::GoalSeek {
                        goal_x_m,
                        goal_y_m,
                        goal_tolerance_m,
                        first_decision_unix_seconds,
                        extra_decision_unix_seconds,
                        ..
                    }
                    | AgentPolicyConfig::ExternalLlm {
                        goal_x_m,
                        goal_y_m,
                        goal_tolerance_m,
                        first_decision_unix_seconds,
                        extra_decision_unix_seconds,
                        ..
                    } => {
                        if !goal_x_m.is_finite() || !goal_y_m.is_finite() {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' goal coordinates must be finite",
                                agent.agent_id
                            )));
                        }
                        if !goal_tolerance_m.is_finite() || *goal_tolerance_m < 0.0 {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' goal_tolerance_m must be finite and non-negative",
                                agent.agent_id
                            )));
                        }
                        if *first_decision_unix_seconds < start
                            || *first_decision_unix_seconds > end
                        {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' first_decision_unix_seconds outside simulation window",
                                agent.agent_id
                            )));
                        }
                        for t in extra_decision_unix_seconds {
                            if *t < start || *t > end {
                                return Err(NullwakeError::Validation(format!(
                                    "agent '{}' extra_decision_unix_seconds {t} outside simulation window",
                                    agent.agent_id
                                )));
                            }
                        }
                    }
                    AgentPolicyConfig::Informant {
                        known_x_m,
                        known_y_m,
                        recipient_id,
                        first_decision_unix_seconds,
                        extra_decision_unix_seconds,
                        ..
                    } => {
                        if !known_x_m.is_finite() || !known_y_m.is_finite() {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' known coordinates must be finite",
                                agent.agent_id
                            )));
                        }
                        if recipient_id.trim().is_empty() || recipient_id == &agent.agent_id {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' informant recipient_id must name a different agent",
                                agent.agent_id
                            )));
                        }
                        if *first_decision_unix_seconds < start
                            || *first_decision_unix_seconds > end
                        {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' first_decision_unix_seconds outside simulation window",
                                agent.agent_id
                            )));
                        }
                        for t in extra_decision_unix_seconds {
                            if *t < start || *t > end {
                                return Err(NullwakeError::Validation(format!(
                                    "agent '{}' extra_decision_unix_seconds {t} outside window",
                                    agent.agent_id
                                )));
                            }
                        }
                    }
                    AgentPolicyConfig::LocationInformed {
                        goal_tolerance_m,
                        first_decision_unix_seconds,
                        extra_decision_unix_seconds,
                        ..
                    } => {
                        if !goal_tolerance_m.is_finite() || *goal_tolerance_m < 0.0 {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' goal_tolerance_m must be finite and non-negative",
                                agent.agent_id
                            )));
                        }
                        if *first_decision_unix_seconds < start
                            || *first_decision_unix_seconds > end
                        {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' first_decision_unix_seconds outside simulation window",
                                agent.agent_id
                            )));
                        }
                        for t in extra_decision_unix_seconds {
                            if *t < start || *t > end {
                                return Err(NullwakeError::Validation(format!(
                                    "agent '{}' extra_decision_unix_seconds {t} outside window",
                                    agent.agent_id
                                )));
                            }
                        }
                    }
                    AgentPolicyConfig::ResourceSeeker {
                        resource_id,
                        quantity,
                        first_decision_unix_seconds,
                        extra_decision_unix_seconds,
                        ..
                    } => {
                        if *quantity == 0 {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' resource_seeker quantity must be positive",
                                agent.agent_id
                            )));
                        }
                        if !resource_id.is_empty()
                            && !self.resources.iter().any(|r| r.resource_id == *resource_id)
                        {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' resource_seeker resource_id '{resource_id}' not in experiment resources",
                                agent.agent_id
                            )));
                        }
                        if *first_decision_unix_seconds < start
                            || *first_decision_unix_seconds > end
                        {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' first_decision_unix_seconds outside simulation window",
                                agent.agent_id
                            )));
                        }
                        for t in extra_decision_unix_seconds {
                            if *t < start || *t > end {
                                return Err(NullwakeError::Validation(format!(
                                    "agent '{}' extra_decision_unix_seconds {t} outside window",
                                    agent.agent_id
                                )));
                            }
                        }
                    }
                    AgentPolicyConfig::CacheExpedition {
                        known_x_m,
                        known_y_m,
                        share_with,
                        resource_id,
                        quantity,
                        goal_tolerance_m,
                        max_acquire_attempts,
                        first_decision_unix_seconds,
                        extra_decision_unix_seconds,
                        ..
                    } => {
                        match (known_x_m, known_y_m) {
                            (Some(x), Some(y)) => {
                                if !x.is_finite() || !y.is_finite() {
                                    return Err(NullwakeError::Validation(format!(
                                        "agent '{}' known coordinates must be finite",
                                        agent.agent_id
                                    )));
                                }
                            }
                            (None, None) => {}
                            _ => {
                                return Err(NullwakeError::Validation(format!(
                                    "agent '{}' known_x_m and known_y_m must both be set or both omitted",
                                    agent.agent_id
                                )));
                            }
                        }
                        if let Some(peer) = share_with {
                            if peer.trim().is_empty() || peer == &agent.agent_id {
                                return Err(NullwakeError::Validation(format!(
                                    "agent '{}' share_with must name a different agent",
                                    agent.agent_id
                                )));
                            }
                        }
                        if *quantity == 0 || *max_acquire_attempts == 0 {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' cache_expedition quantity and max_acquire_attempts must be positive",
                                agent.agent_id
                            )));
                        }
                        if !goal_tolerance_m.is_finite() || *goal_tolerance_m < 0.0 {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' goal_tolerance_m must be finite and non-negative",
                                agent.agent_id
                            )));
                        }
                        if !resource_id.is_empty()
                            && !self.resources.iter().any(|r| r.resource_id == *resource_id)
                        {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' cache_expedition resource_id '{resource_id}' not in experiment resources",
                                agent.agent_id
                            )));
                        }
                        if *first_decision_unix_seconds < start
                            || *first_decision_unix_seconds > end
                        {
                            return Err(NullwakeError::Validation(format!(
                                "agent '{}' first_decision_unix_seconds outside simulation window",
                                agent.agent_id
                            )));
                        }
                        for t in extra_decision_unix_seconds {
                            if *t < start || *t > end {
                                return Err(NullwakeError::Validation(format!(
                                    "agent '{}' extra_decision_unix_seconds {t} outside window",
                                    agent.agent_id
                                )));
                            }
                        }
                    }
                }
                if let AgentPolicyConfig::ExternalLlm {
                    on_failure,
                    max_retries,
                    provider,
                    ..
                } = policy
                {
                    if on_failure != "abort" && on_failure != "fallback_no_action" {
                        return Err(NullwakeError::Validation(format!(
                            "agent '{}' on_failure must be 'abort' or 'fallback_no_action'",
                            agent.agent_id
                        )));
                    }
                    if *max_retries > crate::inference::MAX_INFERENCE_RETRIES {
                        return Err(NullwakeError::Validation(format!(
                            "agent '{}' max_retries exceeds bound {}",
                            agent.agent_id,
                            crate::inference::MAX_INFERENCE_RETRIES
                        )));
                    }
                    match provider {
                        LlmProviderConfig::Mock {
                            behavior,
                            latency_ms: _,
                            fixed_x_m,
                            fixed_y_m,
                            ..
                        } => {
                            let ok = matches!(
                                behavior.as_str(),
                                "navigate"
                                    | "navigate_away"
                                    | "acquire_resource"
                                    | "malformed"
                                    | "timeout"
                                    | "unavailable"
                            );
                            if !ok {
                                return Err(NullwakeError::Validation(format!(
                                    "agent '{}' unknown mock behavior '{behavior}'",
                                    agent.agent_id
                                )));
                            }
                            if behavior == "navigate_away" {
                                match (fixed_x_m, fixed_y_m) {
                                    (Some(x), Some(y)) if x.is_finite() && y.is_finite() => {}
                                    _ => {
                                        return Err(NullwakeError::Validation(format!(
                                            "agent '{}' navigate_away requires finite fixed_x_m/fixed_y_m",
                                            agent.agent_id
                                        )));
                                    }
                                }
                            }
                        }
                        LlmProviderConfig::OpenAiCompatible {
                            endpoint, model, ..
                        } => {
                            if endpoint.trim().is_empty() || model.trim().is_empty() {
                                return Err(NullwakeError::Validation(format!(
                                    "agent '{}' openai_compatible endpoint/model must be non-empty",
                                    agent.agent_id
                                )));
                            }
                            #[cfg(not(feature = "live-inference"))]
                            {
                                // Allow config to parse; runtime construction fails clearly.
                                let _ = endpoint;
                            }
                        }
                    }
                }
            }
        }

        for agent in &self.agents {
            if let Some(AgentPolicyConfig::Informant { recipient_id, .. }) = &agent.policy {
                if !agent_ids.contains(recipient_id) {
                    return Err(NullwakeError::Validation(format!(
                        "agent '{}' informant recipient_id '{recipient_id}' is not a configured agent",
                        agent.agent_id
                    )));
                }
            }
        }
        Ok(())
    }

    pub fn scripted_actions(&self) -> Vec<ScriptedAction> {
        let mut out = Vec::new();
        let mut script_index = 0u32;
        for agent in &self.agents {
            for action in &agent.script {
                out.push(ScriptedAction {
                    action_id: action.action_id.clone(),
                    agent_id: agent.agent_id.clone(),
                    at_unix_seconds: action.at_unix_seconds,
                    kind: action.kind.clone(),
                    script_index,
                });
                script_index = script_index.saturating_add(1);
            }
        }
        out
    }

    pub fn start_instant(&self) -> SimInstant {
        SimInstant::new(self.simulation.start_unix_seconds)
    }

    pub fn duration(&self) -> Result<SimDuration> {
        SimDuration::from_seconds(self.simulation.duration_seconds)
    }

    pub fn time_step(&self) -> Result<SimDuration> {
        SimDuration::from_seconds(self.simulation.time_step_seconds)
    }

    pub fn ambient_kelvin(&self) -> Kelvin {
        Kelvin::from_celsius(self.environment.ambient_temperature_c)
    }

    pub fn wind_speed(&self) -> MetresPerSecond {
        MetresPerSecond(self.environment.wind_speed_m_s)
    }

    pub fn wind_direction(&self) -> DegreesFromNorth {
        DegreesFromNorth(self.environment.wind_direction_deg).normalized()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provenance::Provenance;
    use crate::terrain::{TerrainConfig, TerrainKind, TERRAIN_SCHEMA_VERSION};

    fn sample_config() -> ExperimentConfig {
        ExperimentConfig {
            schema_version: CONFIG_SCHEMA_VERSION.to_string(),
            experiment_id: "test-flat-001".into(),
            assumptions: vec![
                "Ambient temperature and wind are prescribed constants (no weather dynamics)."
                    .into(),
            ],
            engine: EngineRef {
                name: ENGINE_NAME.into(),
                api_version: CONFIG_SCHEMA_VERSION.into(),
            },
            simulation: SimulationParams::new(0, 3600, 60, 42),
            environment: EnvironmentParams {
                ambient_temperature_c: -20.0,
                wind_speed_m_s: 5.0,
                wind_direction_deg: 270.0,
                provenance: Provenance::synthetic(
                    "synthetic ambient field; not historical Dyatlov weather",
                ),
                weather: None,
            },
            terrain: TerrainConfig {
                schema_version: TERRAIN_SCHEMA_VERSION.to_string(),
                kind: TerrainKind::Flat {
                    width_cells: 10,
                    height_cells: 10,
                    cell_size_m: 10.0,
                    elevation_m: 900.0,
                },
                provenance: Provenance::synthetic(
                    "flat synthetic terrain; not historical topography",
                ),
                coordinate_reference: None,
            },
            agents: vec![],
            resources: vec![],
            thermal_objects: vec![],
            on_agent_policy_failure: default_on_agent_policy_failure(),
            communication: CommunicationConfig::default(),
            metadata: ExperimentMetadata {
                description: Some("Unit test fixture".into()),
                case_id: None,
                tags: Some(vec!["synthetic".into(), "m1".into()]),
            },
        }
    }

    #[test]
    fn valid_config_passes() {
        sample_config().validate().unwrap();
    }

    #[test]
    fn rejects_sub_absolute_zero() {
        let mut cfg = sample_config();
        cfg.environment.ambient_temperature_c = -300.0;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_negative_wind() {
        let mut cfg = sample_config();
        cfg.environment.wind_speed_m_s = -1.0;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn toml_roundtrip() {
        let cfg = sample_config();
        let text = cfg.to_toml_string().unwrap();
        let back = ExperimentConfig::from_toml_str(&text).unwrap();
        assert_eq!(cfg, back);
    }
}
