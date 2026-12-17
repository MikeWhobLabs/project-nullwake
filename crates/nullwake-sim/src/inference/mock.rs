//! Deterministic mock inference adapter for CI and experiments.

use std::thread;
use std::time::Duration;

use super::{
    CancelFlag, DecisionRequest, InferenceAdapter, InferenceAdapterError, InferenceFailureKind,
    InferenceResponse, StructuredDecisionOutput, DECISION_OUTPUT_SCHEMA_VERSION,
};
use crate::policy::PolicyActionRequest;

#[derive(Debug, Clone)]
pub enum MockBehavior {
    /// Navigate toward the first configured goal (deterministic).
    NavigateToGoal,
    /// Walk to a fixed destination that is *not* the configured goal (divergence tests).
    NavigateAway { x_m: f64, y_m: f64 },
    /// Request acquire_resource on the first visible resource (M4C latency tests).
    AcquireResource,
    /// Always return non-JSON garbage.
    MalformedOutput,
    /// Sleep then report timeout (wall-clock only).
    Timeout { sleep_ms: u64 },
    /// Respect cancel flag immediately.
    CancelAware,
    /// Return a fixed queue of raw response bodies (one per call).
    ScriptedRaw(Vec<String>),
    /// Return a fixed queue of structured outputs (request_id patched).
    ScriptedActions(Vec<PolicyActionRequest>),
    /// Provider unavailable.
    Unavailable,
}

pub struct MockInferenceAdapter {
    pub provider_id: String,
    pub model_id: String,
    behavior: MockBehavior,
    /// Wall-clock delay applied to successful responses only.
    pub latency_ms: u64,
    call_index: usize,
}

impl MockInferenceAdapter {
    pub fn new(behavior: MockBehavior) -> Self {
        Self {
            provider_id: "mock".into(),
            model_id: "mock-nav-v1".into(),
            behavior,
            latency_ms: 0,
            call_index: 0,
        }
    }

    pub fn with_latency(mut self, latency_ms: u64) -> Self {
        self.latency_ms = latency_ms;
        self
    }

    pub fn navigate() -> Self {
        Self::new(MockBehavior::NavigateToGoal)
    }

    fn apply_latency(&self, cancel: &CancelFlag) -> Result<(), InferenceAdapterError> {
        if self.latency_ms == 0 {
            return Ok(());
        }
        let slice = self.latency_ms.min(20).max(1);
        let steps = (self.latency_ms / slice).max(1);
        for _ in 0..steps {
            if cancel.is_cancelled() {
                return Err(InferenceAdapterError::new(
                    InferenceFailureKind::Cancelled,
                    "mock cancelled during latency sleep",
                ));
            }
            thread::sleep(Duration::from_millis(slice));
        }
        Ok(())
    }
}

impl InferenceAdapter for MockInferenceAdapter {
    fn provider_id(&self) -> &str {
        &self.provider_id
    }

    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn infer(
        &mut self,
        request: &DecisionRequest,
        cancel: &CancelFlag,
    ) -> Result<InferenceResponse, InferenceAdapterError> {
        if cancel.is_cancelled() {
            return Err(InferenceAdapterError::new(
                InferenceFailureKind::Cancelled,
                "mock cancelled",
            ));
        }

        let idx = self.call_index;
        self.call_index += 1;

        match &self.behavior {
            MockBehavior::Unavailable => Err(InferenceAdapterError::new(
                InferenceFailureKind::ProviderUnavailable,
                "mock provider unavailable",
            )),
            MockBehavior::Timeout { sleep_ms } => {
                let slice = (*sleep_ms).min(50);
                let steps = if slice == 0 {
                    1
                } else {
                    ((*sleep_ms) / slice).max(1)
                };
                for _ in 0..steps {
                    if cancel.is_cancelled() {
                        return Err(InferenceAdapterError::new(
                            InferenceFailureKind::Cancelled,
                            "mock cancelled during timeout sleep",
                        ));
                    }
                    thread::sleep(Duration::from_millis(slice));
                }
                Err(InferenceAdapterError::new(
                    InferenceFailureKind::Timeout,
                    format!("mock timed out after {sleep_ms}ms wall-clock"),
                ))
            }
            MockBehavior::CancelAware => {
                if cancel.is_cancelled() {
                    Err(InferenceAdapterError::new(
                        InferenceFailureKind::Cancelled,
                        "mock cancel-aware",
                    ))
                } else {
                    Err(InferenceAdapterError::new(
                        InferenceFailureKind::Cancelled,
                        "mock requires cancellation",
                    ))
                }
            }
            MockBehavior::MalformedOutput => {
                self.apply_latency(cancel)?;
                Ok(InferenceResponse {
                    raw_text: "NOT JSON {{{ totally broken".into(),
                    parsed: None,
                    token_usage: None,
                    wall_clock_latency_ms: self.latency_ms.max(1),
                    provider_id: self.provider_id.clone(),
                    model_id: self.model_id.clone(),
                })
            }
            MockBehavior::ScriptedRaw(bodies) => {
                let raw = bodies.get(idx).cloned().ok_or_else(|| {
                    InferenceAdapterError::new(
                        InferenceFailureKind::ProviderError,
                        "mock scripted raw queue exhausted",
                    )
                })?;
                self.apply_latency(cancel)?;
                Ok(InferenceResponse {
                    raw_text: raw,
                    parsed: None,
                    token_usage: None,
                    wall_clock_latency_ms: self.latency_ms.max(1),
                    provider_id: self.provider_id.clone(),
                    model_id: self.model_id.clone(),
                })
            }
            MockBehavior::ScriptedActions(actions) => {
                let action = actions.get(idx).cloned().ok_or_else(|| {
                    InferenceAdapterError::new(
                        InferenceFailureKind::ProviderError,
                        "mock scripted action queue exhausted",
                    )
                })?;
                self.apply_latency(cancel)?;
                let parsed = StructuredDecisionOutput {
                    schema_version: DECISION_OUTPUT_SCHEMA_VERSION.to_string(),
                    request_id: request.request_id.clone(),
                    action,
                    rationale: Some("mock scripted".into()),
                    outcome_hint: Some("action_requested".into()),
                };
                let raw_text = serde_json::to_string(&parsed).unwrap_or_default();
                Ok(InferenceResponse {
                    raw_text,
                    parsed: Some(parsed),
                    token_usage: Some(super::TokenUsage {
                        prompt_tokens: Some(10),
                        completion_tokens: Some(5),
                        total_tokens: Some(15),
                    }),
                    wall_clock_latency_ms: self.latency_ms.max(1),
                    provider_id: self.provider_id.clone(),
                    model_id: self.model_id.clone(),
                })
            }
            MockBehavior::NavigateAway { x_m, y_m } => {
                let target = crate::space::Position2::new(*x_m, *y_m);
                let obs = &request.observation;
                let at = obs.self_position.distance_to(target) <= 0.0;
                let (action, hint, rationale) = if at {
                    (
                        PolicyActionRequest::None,
                        "no_action",
                        "mock-away: arrived at divergent target",
                    )
                } else if obs.movement_status == crate::agent::MovementStatus::Walking {
                    (
                        PolicyActionRequest::None,
                        "deferred",
                        "mock-away: walk in progress",
                    )
                } else if obs
                    .last_action_outcome
                    .as_ref()
                    .map(|o| o.completed)
                    .unwrap_or(false)
                    && obs.self_position.distance_to(target) <= 0.0
                {
                    (
                        PolicyActionRequest::None,
                        "no_action",
                        "mock-away: completed at divergent target",
                    )
                } else {
                    (
                        PolicyActionRequest::WalkTo {
                            x_m: target.x_m,
                            y_m: target.y_m,
                        },
                        "action_requested",
                        "mock-away: walk_to divergent target",
                    )
                };
                self.apply_latency(cancel)?;
                ok_structured(
                    request,
                    action,
                    hint,
                    rationale,
                    &self.provider_id,
                    &self.model_id,
                    self.latency_ms,
                )
            }
            MockBehavior::AcquireResource => {
                let obs = &request.observation;
                let (action, hint, rationale) = if let Some(out) = &obs.last_resource_outcome {
                    match out.outcome {
                        crate::resource::AllocationOutcome::Allocated => (
                            PolicyActionRequest::None,
                            "goal_satisfied",
                            "mock: resource acquired",
                        ),
                        crate::resource::AllocationOutcome::Rejected => (
                            PolicyActionRequest::None,
                            "goal_unreachable",
                            "mock: resource acquisition rejected",
                        ),
                    }
                } else if let Some(res) = obs.resources.first() {
                    (
                        PolicyActionRequest::AcquireResource {
                            resource_id: res.resource_id.clone(),
                            quantity: 1,
                        },
                        "action_requested",
                        "mock: acquire_resource",
                    )
                } else {
                    (
                        PolicyActionRequest::None,
                        "no_action",
                        "mock: no visible resource",
                    )
                };
                self.apply_latency(cancel)?;
                ok_structured(
                    request,
                    action,
                    hint,
                    rationale,
                    &self.provider_id,
                    &self.model_id,
                    self.latency_ms,
                )
            }
            MockBehavior::NavigateToGoal => {
                let obs = &request.observation;
                let (action, hint, rationale) = if let Some(goal) = obs.goals.first() {
                    let at = obs
                        .self_position
                        .distance_to(crate::space::Position2::new(goal.x_m, goal.y_m))
                        <= goal.tolerance_m;
                    if at {
                        (
                            PolicyActionRequest::None,
                            "goal_satisfied",
                            "mock: already at goal",
                        )
                    } else if obs.movement_status == crate::agent::MovementStatus::Walking {
                        (
                            PolicyActionRequest::None,
                            "deferred",
                            "mock: walk in progress",
                        )
                    } else if let Some(last) = &obs.last_action_outcome {
                        if last.completed {
                            let at_after = obs
                                .self_position
                                .distance_to(crate::space::Position2::new(goal.x_m, goal.y_m))
                                <= goal.tolerance_m;
                            if at_after {
                                (
                                    PolicyActionRequest::None,
                                    "goal_satisfied",
                                    "mock: walk completed at goal",
                                )
                            } else {
                                (
                                    PolicyActionRequest::WalkTo {
                                        x_m: goal.x_m,
                                        y_m: goal.y_m,
                                    },
                                    "action_requested",
                                    "mock: re-issue walk_to",
                                )
                            }
                        } else if last.rejected {
                            (
                                PolicyActionRequest::None,
                                "goal_unreachable",
                                "mock: prior action rejected",
                            )
                        } else {
                            (
                                PolicyActionRequest::WalkTo {
                                    x_m: goal.x_m,
                                    y_m: goal.y_m,
                                },
                                "action_requested",
                                "mock: walk_to goal",
                            )
                        }
                    } else {
                        (
                            PolicyActionRequest::WalkTo {
                                x_m: goal.x_m,
                                y_m: goal.y_m,
                            },
                            "action_requested",
                            "mock: walk_to goal",
                        )
                    }
                } else {
                    (
                        PolicyActionRequest::None,
                        "no_action",
                        "mock: no goal configured",
                    )
                };

                self.apply_latency(cancel)?;
                ok_structured(
                    request,
                    action,
                    hint,
                    rationale,
                    &self.provider_id,
                    &self.model_id,
                    self.latency_ms,
                )
            }
        }
    }
}

fn ok_structured(
    request: &DecisionRequest,
    action: PolicyActionRequest,
    hint: &str,
    rationale: &str,
    provider_id: &str,
    model_id: &str,
    latency_ms: u64,
) -> Result<InferenceResponse, InferenceAdapterError> {
    let parsed = StructuredDecisionOutput {
        schema_version: DECISION_OUTPUT_SCHEMA_VERSION.to_string(),
        request_id: request.request_id.clone(),
        action,
        rationale: Some(rationale.into()),
        outcome_hint: Some(hint.into()),
    };
    let raw_text = serde_json::to_string(&parsed).unwrap_or_default();
    Ok(InferenceResponse {
        raw_text,
        parsed: Some(parsed),
        token_usage: Some(super::TokenUsage {
            prompt_tokens: Some(32),
            completion_tokens: Some(16),
            total_tokens: Some(48),
        }),
        wall_clock_latency_ms: latency_ms.max(2),
        provider_id: provider_id.into(),
        model_id: model_id.into(),
    })
}
