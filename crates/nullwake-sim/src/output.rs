//! Structured simulation output contract.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::action::{ActionEvent, ScriptedAction};
use crate::agent::{AgentState, TrajectorySample};
use crate::config::ExperimentConfig;
use crate::decision::DecisionRecord;
use crate::environment::EnvironmentState;
use crate::error::{NullwakeError, Result};
use crate::message::{MessageCounts, MessageEvent};
use crate::observation::AgentObservation;
use crate::resource::{ResourceEvent, ResourceWorldState};
use crate::rng::SeedInfo;
use crate::thermal::{ThermalLedgerEntry, ThermalObjectState, ThermalWorldState};

pub const OUTPUT_SCHEMA_VERSION: &str = "1.4.0";
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Non-semantic metadata excluded from reproducibility comparisons.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunMetadata {
    pub engine_name: String,
    pub engine_version: String,
    /// Wall-clock ISO-8601 timestamp of the run invocation (not simulation time).
    pub wall_clock_started_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
}

/// Semantic simulation result used for reproducibility gates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationResult {
    pub schema_version: String,
    pub experiment_id: String,
    pub config_digest: String,
    pub seed: SeedInfo,
    pub start_unix_seconds: i64,
    pub end_unix_seconds: i64,
    pub duration_seconds: i64,
    pub time_step_seconds: i64,
    pub ticks_completed: u64,
    pub remainder_seconds: i64,
    pub final_state_hash: String,
    pub checkpoints: Vec<Checkpoint>,
    pub final_environment: EnvironmentState,
    #[serde(default)]
    pub agents: Vec<AgentRunResult>,
    #[serde(default)]
    pub scripted_actions: Vec<ScriptedAction>,
    #[serde(default)]
    pub action_events: Vec<ActionEvent>,
    #[serde(default)]
    pub decision_log: Vec<DecisionRecord>,
    #[serde(default)]
    pub message_events: Vec<MessageEvent>,
    #[serde(default)]
    pub message_counts: MessageCounts,
    #[serde(default)]
    pub resource_events: Vec<ResourceEvent>,
    #[serde(default)]
    pub resource_state: ResourceWorldState,
    /// Passive thermal object states (M5D). Empty when unused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thermal_objects: Vec<ThermalObjectState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thermal_ledgers: Vec<ThermalLedgerEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal_state: Option<ThermalWorldState>,
    pub assumptions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentRunResult {
    pub agent_id: String,
    pub initial_state: AgentState,
    pub final_state: AgentState,
    pub trajectory: Vec<TrajectorySample>,
    pub observations: Vec<AgentObservation>,
    pub agent_state_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub tick: u64,
    pub sim_unix_seconds: i64,
    pub state_hash: String,
    pub ambient_temperature_c: f64,
    pub wind_speed_m_s: f64,
    pub wind_direction_deg: f64,
    #[serde(default)]
    pub agent_positions: Vec<CheckpointAgentPos>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckpointAgentPos {
    pub agent_id: String,
    pub x_m: f64,
    pub y_m: f64,
    pub orientation_deg: f64,
    pub movement_status: crate::agent::MovementStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunBundle {
    pub schema_version: String,
    pub metadata: RunMetadata,
    pub config: ExperimentConfig,
    pub result: SimulationResult,
}

impl RunBundle {
    pub fn write_json(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)?;
        fs::write(path, text)?;
        Ok(())
    }

    pub fn read_json(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)?;
        let bundle: Self = serde_json::from_str(&text)?;
        // Accept prior versions; 1.0.0 lacks agent fields (serde defaults).
        let ok = matches!(
            bundle.schema_version.as_str(),
            "1.0.0" | "1.1.0" | "1.2.0" | "1.3.0" | "1.4.0"
        );
        if !ok {
            return Err(NullwakeError::Validation(format!(
                "unsupported output schema_version '{}'; expected 1.0.0–1.4.0",
                bundle.schema_version
            )));
        }
        Ok(bundle)
    }

    /// Semantic payload for comparison (excludes wall-clock / path metadata).
    pub fn semantic(&self) -> &SimulationResult {
        &self.result
    }
}

/// Payload included in `final_state_hash` (physical world + resource ledger).
///
/// Thermal objects omitted when empty so legacy hashes stay stable.
#[derive(Debug, Clone, Serialize)]
pub struct SemanticWorldHash<'a> {
    pub environment: &'a EnvironmentState,
    pub agents: &'a [AgentState],
    pub resources: &'a ResourceWorldState,
    #[serde(skip_serializing_if = "slice_empty")]
    pub thermal_objects: &'a [ThermalObjectState],
}

fn slice_empty<T>(s: &[T]) -> bool {
    s.is_empty()
}
