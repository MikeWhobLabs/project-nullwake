//! Bounded agent observations (M2 recording + M3A–M4C decision input).
//!
//! Policies receive this **owned value type** only. They never receive
//! references into authoritative mutable simulation state, shared caches,
//! terrain grids, RNG handles, or hidden peer private state.
//!
//! # What a policy can observe
//!
//! | Field | Meaning | Source |
//! |---|---|---|
//! | `self_position` / orientation / movement | Local kinematics | Direct (synthetic perfect awareness) |
//! | ambient temperature / wind | Local environment scalars | Direct local sample at agent `(x,y,t)` (M5B); no grids |
//! | `goals` | Known goal list | Configured (M3A) |
//! | `available_actions` | Action menu | Engine-provided specs |
//! | `last_action_outcome` | Latest Completed/Rejected summary | Remembered terminal event |
//! | `peers` | Bounded peer kinematics (M4B) | PreDecisionSnapshot + sensing radius |
//! | `inbox` | Delivered messages only (M4B) | MessageBus inbox at snapshot time |
//! | `resources` | Locally visible shared resources (M4C) | Pre-decision resource snapshot |
//! | `last_resource_outcome` | Prior acquisition result (M4C) | ResourceWorld after previous batch |
//!
//! Peer goals, peer policies, undelivered messages, pending acquisition
//! requests, and hidden environment state are **not** exposed.

use serde::{Deserialize, Serialize};

use crate::agent::{AgentState, MovementStatus};
use crate::environment::EnvironmentState;
use crate::message::{InboxMessage, PeerObservation};
use crate::resource::{ResourceObservation, ResourceOutcomeSummary};
use crate::space::Position2;

pub const OBSERVATION_SCHEMA_VERSION: &str = "1.3.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeSource {
    /// Measured from authoritative state exposed as local self-knowledge.
    DirectObservation,
    /// Provided by experiment configuration (not sensed).
    Configured,
    /// Derived by the agent from prior observations/outcomes.
    Inferred,
    /// Recalled from prior decisions/outcomes.
    Remembered,
    /// Acquired via an explicit delivered message (M4B).
    Communicated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnownGoal {
    pub goal_id: String,
    pub x_m: f64,
    pub y_m: f64,
    pub tolerance_m: f64,
    pub source: KnowledgeSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvailableActionSpec {
    Wait,
    WalkTo,
    Stop,
    /// One-to-one structured message (M4B).
    SendMessage,
    /// Request acquisition from a shared resource (M4C).
    AcquireResource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionOutcomeSummary {
    pub action_id: String,
    pub action_type: String,
    pub completed: bool,
    pub rejected: bool,
    /// Simulation time when the resolver emitted Completed/Rejected.
    pub physical_event_unix_seconds: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentObservation {
    pub schema_version: String,
    pub sim_unix_seconds: i64,
    pub agent_id: String,
    pub self_position: Position2,
    pub self_orientation_deg: f64,
    pub movement_status: MovementStatus,
    pub position_knowledge: KnowledgeSource,
    pub ambient_temperature_c: f64,
    pub wind_speed_m_s: f64,
    pub wind_direction_deg: f64,
    #[serde(default)]
    pub goals: Vec<KnownGoal>,
    #[serde(default)]
    pub available_actions: Vec<AvailableActionSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_action_outcome: Option<ActionOutcomeSummary>,
    /// Peer kinematics from the pre-decision snapshot (empty when sensing off).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub peers: Vec<PeerObservation>,
    /// Messages delivered to this agent at or before snapshot time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inbox: Vec<InboxMessage>,
    /// Locally visible resources from the pre-decision snapshot (M4C).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resources: Vec<ResourceObservation>,
    /// Last resolved acquisition outcome for this agent (if any).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_resource_outcome: Option<ResourceOutcomeSummary>,
    /// Ground-contact elevation (terrain_surface). Absent in legacy planar mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground_elevation_m: Option<f64>,
    /// Active movement mode string when terrain-aware fields are populated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub movement_mode: Option<String>,
    /// Local terrain slope magnitude in degrees at the agent position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_terrain_slope_deg: Option<f64>,
    /// Remaining surface distance to the active walk destination, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remaining_surface_distance_m: Option<f64>,
}

impl AgentObservation {
    /// Build a tick-snapshot observation (M2 trajectory logging).
    pub fn from_state(agent: &AgentState, env: &EnvironmentState) -> Self {
        let (t_c, w_spd, w_dir) =
            env.local_ambient(agent.position.x_m, agent.position.y_m, env.sim_unix_seconds);
        Self {
            schema_version: OBSERVATION_SCHEMA_VERSION.to_string(),
            sim_unix_seconds: env.sim_unix_seconds,
            agent_id: agent.agent_id.clone(),
            self_position: agent.position,
            self_orientation_deg: agent.orientation_deg,
            movement_status: agent.movement_status,
            position_knowledge: KnowledgeSource::DirectObservation,
            ambient_temperature_c: t_c,
            wind_speed_m_s: w_spd,
            wind_direction_deg: w_dir,
            goals: vec![],
            available_actions: vec![
                AvailableActionSpec::Wait,
                AvailableActionSpec::WalkTo,
                AvailableActionSpec::Stop,
            ],
            last_action_outcome: None,
            peers: vec![],
            inbox: vec![],
            resources: vec![],
            last_resource_outcome: None,
            ground_elevation_m: agent.ground_elevation_m,
            movement_mode: None,
            local_terrain_slope_deg: None,
            remaining_surface_distance_m: None,
        }
    }

    pub fn for_decision(
        agent: &AgentState,
        sim_unix_seconds: i64,
        ambient_temperature_c: f64,
        wind_speed_m_s: f64,
        wind_direction_deg: f64,
        goals: Vec<KnownGoal>,
        last_action_outcome: Option<ActionOutcomeSummary>,
    ) -> Self {
        Self {
            schema_version: OBSERVATION_SCHEMA_VERSION.to_string(),
            sim_unix_seconds,
            agent_id: agent.agent_id.clone(),
            self_position: agent.position,
            self_orientation_deg: agent.orientation_deg,
            movement_status: agent.movement_status,
            position_knowledge: KnowledgeSource::DirectObservation,
            ambient_temperature_c,
            wind_speed_m_s,
            wind_direction_deg,
            goals,
            available_actions: vec![
                AvailableActionSpec::Wait,
                AvailableActionSpec::WalkTo,
                AvailableActionSpec::Stop,
            ],
            last_action_outcome,
            peers: vec![],
            inbox: vec![],
            resources: vec![],
            last_resource_outcome: None,
            ground_elevation_m: agent.ground_elevation_m,
            movement_mode: None,
            local_terrain_slope_deg: None,
            remaining_surface_distance_m: None,
        }
    }

    pub fn with_peers(mut self, peers: Vec<PeerObservation>) -> Self {
        self.peers = peers;
        self
    }

    pub fn with_inbox(mut self, inbox: Vec<InboxMessage>) -> Self {
        self.inbox = inbox;
        self
    }

    pub fn with_resources(mut self, resources: Vec<ResourceObservation>) -> Self {
        let has_resources = !resources.is_empty();
        self.resources = resources;
        if has_resources {
            self = self.with_acquire_resource_action();
        }
        self
    }

    pub fn with_last_resource_outcome(mut self, outcome: Option<ResourceOutcomeSummary>) -> Self {
        self.last_resource_outcome = outcome;
        self
    }

    pub fn with_send_message_action(mut self) -> Self {
        if !self
            .available_actions
            .iter()
            .any(|a| matches!(a, AvailableActionSpec::SendMessage))
        {
            self.available_actions
                .push(AvailableActionSpec::SendMessage);
        }
        self
    }

    pub fn with_acquire_resource_action(mut self) -> Self {
        if !self
            .available_actions
            .iter()
            .any(|a| matches!(a, AvailableActionSpec::AcquireResource))
        {
            self.available_actions
                .push(AvailableActionSpec::AcquireResource);
        }
        self
    }
}
