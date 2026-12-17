//! Scripted human agent state (M2).
//!
//! The agent requests actions; the simulation engine owns physical state.

use serde::{Deserialize, Serialize};

use crate::space::Position2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MovementStatus {
    Stationary,
    Walking,
    Waiting,
}

/// Placeholder for physiology/equipment fields not yet modeled.
///
/// These values must not influence M2 outcomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservedUnmodeled {
    pub modeled: bool,
    pub notes: String,
}

impl ReservedUnmodeled {
    pub fn placeholder(notes: impl Into<String>) -> Self {
        Self {
            modeled: false,
            notes: notes.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentState {
    pub agent_id: String,
    pub position: Position2,
    /// Degrees clockwise from true north.
    pub orientation_deg: f64,
    pub movement_status: MovementStatus,
    /// Configured walk speed (m/s). Authoritative for movement resolution.
    /// In `legacy_planar` this is horizontal m/s; in `terrain_surface` surface m/s.
    pub walk_speed_m_s: f64,
    /// Ground-contact elevation from terrain sample. Set only in terrain_surface mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground_elevation_m: Option<f64>,
    /// Cumulative surface distance travelled (terrain_surface). Absent in planar mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cumulative_surface_distance_m: Option<f64>,
    pub clothing: ReservedUnmodeled,
    pub energy: ReservedUnmodeled,
    pub exposure: ReservedUnmodeled,
    pub injury: ReservedUnmodeled,
}

impl AgentState {
    pub fn new(
        agent_id: impl Into<String>,
        position: Position2,
        orientation_deg: f64,
        walk_speed_m_s: f64,
    ) -> Self {
        Self {
            agent_id: agent_id.into(),
            position,
            orientation_deg: crate::space::normalize_deg(orientation_deg),
            movement_status: MovementStatus::Stationary,
            walk_speed_m_s,
            ground_elevation_m: None,
            cumulative_surface_distance_m: None,
            clothing: ReservedUnmodeled::placeholder(
                "Clothing/insulation reserved for M2+; unmodeled in M2.",
            ),
            energy: ReservedUnmodeled::placeholder("Energy/exertion reserved; unmodeled in M2."),
            exposure: ReservedUnmodeled::placeholder("Thermal exposure reserved; unmodeled in M2."),
            injury: ReservedUnmodeled::placeholder("Injury reserved; unmodeled in M2."),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrajectorySample {
    pub sim_unix_seconds: i64,
    pub tick: u64,
    pub position: Position2,
    pub orientation_deg: f64,
    pub movement_status: MovementStatus,
    /// Ground elevation along the trajectory (terrain_surface). Omitted in planar mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground_elevation_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cumulative_surface_distance_m: Option<f64>,
}
