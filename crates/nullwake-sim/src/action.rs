//! Scripted action requests. Agents propose; the engine validates and resolves.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::space::Position2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionKind {
    Wait { duration_seconds: i64 },
    WalkTo { x_m: f64, y_m: f64 },
    Stop,
}

impl ActionKind {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Wait { .. } => "wait",
            Self::WalkTo { .. } => "walk_to",
            Self::Stop => "stop",
        }
    }
}

/// Immutable scripted action request (simulation-time scheduled).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptedAction {
    /// Stable identifier for logging (unique within an experiment).
    pub action_id: String,
    pub agent_id: String,
    /// Absolute simulation unix seconds when the request is applied.
    pub at_unix_seconds: i64,
    pub kind: ActionKind,
    /// Deterministic tie-break: ascending script index from configuration order.
    pub script_index: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionRejectReason {
    UnknownAgent,
    OutOfBoundsDestination,
    NonFiniteCoordinate,
    NonPositiveWaitDuration,
    NonPositiveWalkSpeed,
    ActionTimeOutOfRange,
    DuplicateActionId,
    /// Terrain-surface path left the sampling domain or failed validation.
    InvalidTerrainPath,
    /// Surface-distance integration could not meet tolerance / produced non-finite results.
    SurfaceIntegrationFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionEventKind {
    Accepted,
    Rejected,
    Started,
    Progress,
    Completed,
    Interrupted,
    IncompleteAtEnd,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionEvent {
    pub sim_unix_seconds: i64,
    pub tick: u64,
    pub action_id: String,
    pub agent_id: String,
    pub action_type: String,
    pub event: ActionEventKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<ActionRejectReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Position2>,
}

pub fn validate_action_kind(kind: &ActionKind) -> Result<()> {
    match kind {
        ActionKind::Wait { duration_seconds } => {
            if *duration_seconds <= 0 {
                return Err(NullwakeError::Validation(
                    "wait duration_seconds must be positive".into(),
                ));
            }
        }
        ActionKind::WalkTo { x_m, y_m } => {
            if !x_m.is_finite() || !y_m.is_finite() {
                return Err(NullwakeError::Validation(
                    "walk_to coordinates must be finite".into(),
                ));
            }
        }
        ActionKind::Stop => {}
    }
    Ok(())
}
