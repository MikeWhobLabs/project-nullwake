//! External LLM / adapter-backed policy (M3B).
//!
//! Intelligence proposes. The controller validates. Physics disposes.

use crate::error::{NullwakeError, Result};
use crate::inference::{
    digest_request, digest_response_text, infer_with_retries, parse_structured_output, CancelFlag,
    DecisionRequest, InferenceAdapter, InferenceFailureKind, InferenceProvenance, ValidationStatus,
};
use crate::observation::AgentObservation;
use crate::policy::{
    AgentPolicy, DecisionContext, DecisionOutcomeKind, PolicyActionRequest, PolicyDecision,
};
use crate::prompt::PromptBundle;
use crate::proposal::validate_proposal;
use crate::space::DomainBounds;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnInferenceFailure {
    /// Terminate the simulation with a structured policy failure.
    Abort,
    /// Use an explicit no-action fallback and record `fallback_used`.
    FallbackNoAction,
}

pub struct LlmAgentPolicy {
    pub policy_id: String,
    pub policy_version: String,
    prompts: PromptBundle,
    adapter: Box<dyn InferenceAdapter>,
    domain: DomainBounds,
    on_failure: OnInferenceFailure,
    max_retries: u32,
    cancel: CancelFlag,
    pub last_provenance: Option<InferenceProvenance>,
    issued_walk: bool,
    terminal: bool,
}

impl LlmAgentPolicy {
    pub fn new(
        adapter: Box<dyn InferenceAdapter>,
        domain: DomainBounds,
        on_failure: OnInferenceFailure,
        max_retries: u32,
    ) -> Self {
        Self {
            policy_id: "llm_external".into(),
            policy_version: "1.0.0".into(),
            prompts: PromptBundle::neutral_default(),
            adapter,
            domain,
            on_failure,
            max_retries,
            cancel: CancelFlag::new(),
            last_provenance: None,
            issued_walk: false,
            terminal: false,
        }
    }

    pub fn with_prompts(mut self, prompts: PromptBundle) -> Self {
        self.prompts = prompts;
        self
    }

    pub fn with_identity(mut self, policy_id: String, policy_version: String) -> Self {
        self.policy_id = policy_id;
        self.policy_version = policy_version;
        self
    }

    pub fn cancel_flag(&self) -> &CancelFlag {
        &self.cancel
    }

    fn fail(
        &mut self,
        kind: InferenceFailureKind,
        detail: String,
        latency_ms: u64,
        request: Option<&DecisionRequest>,
        response_digest: Option<String>,
    ) -> Result<PolicyDecision> {
        let provenance = InferenceProvenance {
            provider_id: self.adapter.provider_id().to_string(),
            model_id: self.adapter.model_id().to_string(),
            prompt_system_version: self.prompts.system.version.clone(),
            prompt_profile_id: self.prompts.profile.profile_id.clone(),
            prompt_profile_version: self.prompts.profile.version.clone(),
            request_id: request.map(|r| r.request_id.clone()).unwrap_or_default(),
            request_digest: request
                .map(|r| digest_request(r).unwrap_or_default())
                .unwrap_or_default(),
            response_digest,
            validation_status: ValidationStatus::Rejected,
            wall_clock_latency_ms: latency_ms,
            token_usage: None,
            failure: Some(kind.clone()),
            fallback_used: matches!(self.on_failure, OnInferenceFailure::FallbackNoAction),
            failure_detail: Some(detail.clone()),
        };
        self.last_provenance = Some(provenance.clone());

        match self.on_failure {
            OnInferenceFailure::Abort => {
                Err(NullwakeError::PolicyFailure(format!("{kind:?}: {detail}")))
            }
            OnInferenceFailure::FallbackNoAction => Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::PolicyFailed,
                action: PolicyActionRequest::None,
                rationale: format!("fallback no_action after {kind:?}: {detail}"),
                next_decision_unix_seconds: None,
                inference: Some(provenance),
            }),
        }
    }
}

impl AgentPolicy for LlmAgentPolicy {
    fn policy_id(&self) -> &str {
        &self.policy_id
    }

    fn policy_version(&self) -> &str {
        &self.policy_version
    }

    fn decide(
        &mut self,
        observation: &AgentObservation,
        context: &DecisionContext,
    ) -> Result<PolicyDecision> {
        if context.decisions_already_this_instant >= context.max_decisions_per_instant {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::RejectedByGuard,
                action: PolicyActionRequest::None,
                rationale: "zero-time loop guard".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        if self.terminal {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::NoAction,
                action: PolicyActionRequest::None,
                rationale: "llm policy already terminal".into(),
                next_decision_unix_seconds: None,
                inference: self.last_provenance.clone(),
            });
        }

        let request = DecisionRequest::new(
            observation.agent_id.clone(),
            context.decision_index,
            context.sim_unix_seconds,
            context.tick,
            observation.clone(),
            self.prompts.system.text.clone(),
            self.prompts.profile.text.clone(),
        )?;

        let infer_result = infer_with_retries(
            self.adapter.as_mut(),
            &request,
            &self.cancel,
            self.max_retries,
        );

        let response = match infer_result {
            Ok(r) => r,
            Err(e) => {
                return self.fail(e.kind, e.detail, 0, Some(&request), None);
            }
        };

        let response_digest = Some(digest_response_text(&response.raw_text));
        let parsed = match response.parsed.clone() {
            Some(p) => p,
            None => match parse_structured_output(&response.raw_text) {
                Ok(p) => p,
                Err(e) => {
                    return self.fail(
                        e.kind,
                        e.detail,
                        response.wall_clock_latency_ms,
                        Some(&request),
                        response_digest,
                    );
                }
            },
        };

        match validate_proposal(&parsed, &request.request_id, observation, &self.domain) {
            Ok(mut decision) => {
                if matches!(decision.action, PolicyActionRequest::WalkTo { .. }) {
                    self.issued_walk = true;
                }
                if matches!(
                    decision.outcome,
                    DecisionOutcomeKind::GoalSatisfied | DecisionOutcomeKind::GoalUnreachable
                ) {
                    self.terminal = true;
                }
                let provenance = InferenceProvenance {
                    provider_id: response.provider_id.clone(),
                    model_id: response.model_id.clone(),
                    prompt_system_version: self.prompts.system.version.clone(),
                    prompt_profile_id: self.prompts.profile.profile_id.clone(),
                    prompt_profile_version: self.prompts.profile.version.clone(),
                    request_id: request.request_id.clone(),
                    request_digest: digest_request(&request)?,
                    response_digest,
                    validation_status: ValidationStatus::Accepted,
                    wall_clock_latency_ms: response.wall_clock_latency_ms,
                    token_usage: response.token_usage.clone(),
                    failure: None,
                    fallback_used: false,
                    failure_detail: None,
                };
                self.last_provenance = Some(provenance.clone());
                decision.inference = Some(provenance);
                // Keep completion-triggered re-eval for walks (engine schedules).
                let _ = self.issued_walk;
                Ok(decision)
            }
            Err(rej) => self.fail(
                rej.kind,
                rej.detail,
                response.wall_clock_latency_ms,
                Some(&request),
                response_digest,
            ),
        }
    }
}
