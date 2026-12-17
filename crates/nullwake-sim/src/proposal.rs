//! Independent validation of external decision proposals (M3B).
//!
//! The model never mutates simulation state. Only validated proposals may be
//! converted into `PolicyDecision` values for the controller/resolver.

use crate::inference::{
    InferenceFailureKind, StructuredDecisionOutput, DECISION_OUTPUT_SCHEMA_VERSION,
};
use crate::observation::{AgentObservation, AvailableActionSpec};
use crate::policy::{DecisionOutcomeKind, PolicyActionRequest, PolicyDecision};
use crate::space::DomainBounds;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalRejection {
    pub kind: InferenceFailureKind,
    pub detail: String,
}

impl ProposalRejection {
    pub fn new(kind: InferenceFailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

/// Validate structured output against the observation and action contract.
pub fn validate_proposal(
    output: &StructuredDecisionOutput,
    expected_request_id: &str,
    observation: &AgentObservation,
    domain: &DomainBounds,
) -> Result<PolicyDecision, ProposalRejection> {
    if output.schema_version != DECISION_OUTPUT_SCHEMA_VERSION {
        return Err(ProposalRejection::new(
            InferenceFailureKind::SchemaMismatch,
            format!(
                "output schema_version '{}' != '{DECISION_OUTPUT_SCHEMA_VERSION}'",
                output.schema_version
            ),
        ));
    }
    if output.request_id != expected_request_id {
        return Err(ProposalRejection::new(
            InferenceFailureKind::StaleResponse,
            format!(
                "request_id mismatch: got '{}', expected '{expected_request_id}'",
                output.request_id
            ),
        ));
    }
    if observation.agent_id.is_empty() {
        return Err(ProposalRejection::new(
            InferenceFailureKind::InvalidAction,
            "observation missing agent_id",
        ));
    }

    validate_action(&output.action, observation, domain)?;

    let outcome = match output.outcome_hint.as_deref() {
        Some("goal_satisfied") => DecisionOutcomeKind::GoalSatisfied,
        Some("goal_unreachable") => DecisionOutcomeKind::GoalUnreachable,
        Some("deferred") => DecisionOutcomeKind::Deferred,
        Some("no_action") => DecisionOutcomeKind::NoAction,
        Some("action_requested") | None => {
            if matches!(output.action, PolicyActionRequest::None) {
                DecisionOutcomeKind::NoAction
            } else {
                DecisionOutcomeKind::ActionRequested
            }
        }
        Some(other) => {
            return Err(ProposalRejection::new(
                InferenceFailureKind::MalformedResponse,
                format!("unknown outcome_hint '{other}'"),
            ));
        }
    };

    // Goal hints must be consistent with action.
    if outcome == DecisionOutcomeKind::ActionRequested
        && matches!(output.action, PolicyActionRequest::None)
    {
        return Err(ProposalRejection::new(
            InferenceFailureKind::InvalidAction,
            "action_requested outcome requires a concrete action",
        ));
    }

    Ok(PolicyDecision {
        outcome,
        action: output.action.clone(),
        rationale: output
            .rationale
            .clone()
            .unwrap_or_else(|| "external policy proposal".into()),
        next_decision_unix_seconds: None,
        inference: None,
    })
}

fn validate_action(
    action: &PolicyActionRequest,
    observation: &AgentObservation,
    domain: &DomainBounds,
) -> Result<(), ProposalRejection> {
    let available = &observation.available_actions;
    match action {
        PolicyActionRequest::None => Ok(()),
        PolicyActionRequest::Stop => {
            require_available(available, AvailableActionSpec::Stop)?;
            Ok(())
        }
        PolicyActionRequest::Wait { duration_seconds } => {
            require_available(available, AvailableActionSpec::Wait)?;
            if *duration_seconds <= 0 {
                return Err(ProposalRejection::new(
                    InferenceFailureKind::InvalidAction,
                    "wait duration_seconds must be positive",
                ));
            }
            Ok(())
        }
        PolicyActionRequest::WalkTo { x_m, y_m } => {
            require_available(available, AvailableActionSpec::WalkTo)?;
            if !x_m.is_finite() || !y_m.is_finite() {
                return Err(ProposalRejection::new(
                    InferenceFailureKind::InvalidAction,
                    "walk_to coordinates must be finite",
                ));
            }
            let pos = crate::space::Position2::new(*x_m, *y_m);
            if !domain.contains(pos) {
                return Err(ProposalRejection::new(
                    InferenceFailureKind::InvalidAction,
                    format!(
                        "walk_to ({}, {}) outside domain [0,{}]x[0,{}]",
                        x_m, y_m, domain.max_x_m, domain.max_y_m
                    ),
                ));
            }
            Ok(())
        }
        PolicyActionRequest::SendMessage {
            recipient_id,
            payload,
            ..
        } => {
            require_available(available, AvailableActionSpec::SendMessage)?;
            if recipient_id.trim().is_empty() {
                return Err(ProposalRejection::new(
                    InferenceFailureKind::InvalidAction,
                    "send_message recipient_id must be non-empty",
                ));
            }
            payload.validate().map_err(|e| {
                ProposalRejection::new(InferenceFailureKind::InvalidAction, format!("{e}"))
            })?;
            Ok(())
        }
        PolicyActionRequest::AcquireResource {
            resource_id,
            quantity,
        } => {
            require_available(available, AvailableActionSpec::AcquireResource)?;
            if resource_id.trim().is_empty() {
                return Err(ProposalRejection::new(
                    InferenceFailureKind::InvalidAction,
                    "acquire_resource resource_id must be non-empty",
                ));
            }
            if *quantity == 0 {
                return Err(ProposalRejection::new(
                    InferenceFailureKind::InvalidAction,
                    "acquire_resource quantity must be positive",
                ));
            }
            Ok(())
        }
    }
}

fn require_available(
    available: &[AvailableActionSpec],
    need: AvailableActionSpec,
) -> Result<(), ProposalRejection> {
    if available.contains(&need) {
        Ok(())
    } else {
        Err(ProposalRejection::new(
            InferenceFailureKind::InvalidAction,
            format!("action {need:?} not in available_actions"),
        ))
    }
}
