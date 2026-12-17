//! Explicit experiment lifecycle states and forward-only transitions.

use serde::{Deserialize, Serialize};

use crate::error::{ResearchError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExperimentLifecycleState {
    Draft,
    Registered,
    PredictionsLocked,
    Running,
    Completed,
    Invalidated,
    Archived,
}

impl ExperimentLifecycleState {
    /// True once predictions/definitions are locked and must not be silently edited in place.
    pub fn is_definition_immutable(self) -> bool {
        matches!(
            self,
            Self::PredictionsLocked
                | Self::Running
                | Self::Completed
                | Self::Invalidated
                | Self::Archived
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleTransitionRecord {
    pub from: ExperimentLifecycleState,
    pub to: ExperimentLifecycleState,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded_at_utc: Option<String>,
}

/// Enforce a strict forward-only experiment lifecycle DAG.
pub fn validate_transition(
    from: ExperimentLifecycleState,
    to: ExperimentLifecycleState,
) -> Result<()> {
    use ExperimentLifecycleState as S;
    let allowed = matches!(
        (from, to),
        (S::Draft, S::Registered)
            | (S::Draft, S::Invalidated)
            | (S::Registered, S::PredictionsLocked)
            | (S::Registered, S::Invalidated)
            | (S::PredictionsLocked, S::Running)
            | (S::PredictionsLocked, S::Invalidated)
            | (S::Running, S::Completed)
            | (S::Running, S::Invalidated)
            | (S::Completed, S::Archived)
            | (S::Completed, S::Invalidated)
            | (S::Invalidated, S::Archived)
    );
    if !allowed {
        return Err(ResearchError::LifecycleViolation(format!(
            "illegal experiment lifecycle transition from {:?} to {:?}",
            from, to
        )));
    }
    Ok(())
}
