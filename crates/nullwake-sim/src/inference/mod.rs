//! Provider-neutral inference boundary (M3B).
//!
//! Inference runs **outside** simulation time: the engine pauses at a decision
//! timestamp, builds an immutable observation, and only then calls an adapter.
//! Wall-clock latency never advances `SimClock`.

mod mock;
#[cfg(feature = "live-inference")]
mod openai;

pub use mock::{MockBehavior, MockInferenceAdapter};

#[cfg(feature = "live-inference")]
pub use openai::OpenAiCompatibleAdapter;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::observation::AgentObservation;
use crate::policy::PolicyActionRequest;

pub const DECISION_OUTPUT_SCHEMA_VERSION: &str = "1.0.0";
pub const INFERENCE_API_VERSION: &str = "1.0.0";

/// Bound on adapter retries for a single decision request.
pub const MAX_INFERENCE_RETRIES: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InferenceFailureKind {
    ProviderUnavailable,
    Timeout,
    Cancelled,
    MalformedResponse,
    InvalidAction,
    UnsupportedCapability,
    ProviderError,
    RetryExhausted,
    StaleResponse,
    SchemaMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_tokens: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationStatus {
    Accepted,
    Rejected,
    Skipped,
}

/// Immutable decision request handed to an external adapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionRequest {
    pub schema_version: String,
    pub request_id: String,
    pub agent_id: String,
    pub decision_index: u64,
    pub sim_unix_seconds: i64,
    pub tick: u64,
    pub observation: AgentObservation,
    pub observation_digest: String,
    pub system_prompt: String,
    pub profile_prompt: String,
    pub output_schema_hint: String,
}

impl DecisionRequest {
    pub fn new(
        agent_id: impl Into<String>,
        decision_index: u64,
        sim_unix_seconds: i64,
        tick: u64,
        observation: AgentObservation,
        system_prompt: String,
        profile_prompt: String,
    ) -> Result<Self> {
        let observation_digest = hash_json(&observation)?;
        let agent_id = agent_id.into();
        let request_id = hash_json(&(
            &agent_id,
            decision_index,
            sim_unix_seconds,
            &observation_digest,
        ))?;
        Ok(Self {
            schema_version: INFERENCE_API_VERSION.to_string(),
            request_id,
            agent_id,
            decision_index,
            sim_unix_seconds,
            tick,
            observation,
            observation_digest,
            system_prompt,
            profile_prompt,
            output_schema_hint: structured_output_schema_hint(),
        })
    }
}

/// Structured model output (validated independently of the provider).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructuredDecisionOutput {
    pub schema_version: String,
    pub request_id: String,
    pub action: PolicyActionRequest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome_hint: Option<String>,
}

fn structured_output_schema_hint() -> String {
    format!(
        "Respond with JSON only matching schema_version={DECISION_OUTPUT_SCHEMA_VERSION}: \
         {{ \"schema_version\": \"{DECISION_OUTPUT_SCHEMA_VERSION}\", \"request_id\": \"<echo>\", \
         \"action\": {{ \"type\": \"none\" }} | {{ \"type\": \"wait\", \"duration_seconds\": <i64> }} | \
         {{ \"type\": \"walk_to\", \"x_m\": <f64>, \"y_m\": <f64> }} | {{ \"type\": \"stop\" }}, \
         \"rationale\": \"<optional short string>\", \"outcome_hint\": \"action_requested|no_action|goal_satisfied|goal_unreachable|deferred\" }}"
    )
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InferenceResponse {
    pub raw_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parsed: Option<StructuredDecisionOutput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_usage: Option<TokenUsage>,
    pub wall_clock_latency_ms: u64,
    pub provider_id: String,
    pub model_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InferenceProvenance {
    pub provider_id: String,
    pub model_id: String,
    pub prompt_system_version: String,
    pub prompt_profile_id: String,
    pub prompt_profile_version: String,
    pub request_id: String,
    pub request_digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_digest: Option<String>,
    pub validation_status: ValidationStatus,
    pub wall_clock_latency_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_usage: Option<TokenUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<InferenceFailureKind>,
    pub fallback_used: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_detail: Option<String>,
}

/// Cancellation token for in-flight inference (wall-clock only).
#[derive(Debug, Default)]
pub struct CancelFlag {
    flag: AtomicBool,
}

impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone)]
pub struct InferenceAdapterConfig {
    pub provider_id: String,
    pub model_id: String,
    pub timeout_ms: u64,
    pub max_retries: u32,
}

impl Default for InferenceAdapterConfig {
    fn default() -> Self {
        Self {
            provider_id: "mock".into(),
            model_id: "mock-nav-v1".into(),
            timeout_ms: 5_000,
            max_retries: 0,
        }
    }
}

/// Provider-neutral inference port. Implementations must not touch sim state.
pub trait InferenceAdapter: Send {
    fn provider_id(&self) -> &str;
    fn model_id(&self) -> &str;

    fn infer(
        &mut self,
        request: &DecisionRequest,
        cancel: &CancelFlag,
    ) -> std::result::Result<InferenceResponse, InferenceAdapterError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InferenceAdapterError {
    pub kind: InferenceFailureKind,
    pub detail: String,
}

impl InferenceAdapterError {
    pub fn new(kind: InferenceFailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

impl std::fmt::Display for InferenceAdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

impl std::error::Error for InferenceAdapterError {}

/// Run adapter with bounded retries for transient failures only.
pub fn infer_with_retries(
    adapter: &mut dyn InferenceAdapter,
    request: &DecisionRequest,
    cancel: &CancelFlag,
    max_retries: u32,
) -> std::result::Result<InferenceResponse, InferenceAdapterError> {
    let max_retries = max_retries.min(MAX_INFERENCE_RETRIES);
    let mut attempt = 0u32;
    loop {
        if cancel.is_cancelled() {
            return Err(InferenceAdapterError::new(
                InferenceFailureKind::Cancelled,
                "inference cancelled before attempt",
            ));
        }
        let started = Instant::now();
        match adapter.infer(request, cancel) {
            Ok(mut resp) => {
                if resp.wall_clock_latency_ms == 0 {
                    resp.wall_clock_latency_ms = started.elapsed().as_millis() as u64;
                }
                return Ok(resp);
            }
            Err(e) => {
                let retryable = matches!(
                    e.kind,
                    InferenceFailureKind::Timeout
                        | InferenceFailureKind::ProviderUnavailable
                        | InferenceFailureKind::ProviderError
                );
                if !retryable || attempt >= max_retries {
                    if attempt >= max_retries
                        && retryable
                        && !matches!(e.kind, InferenceFailureKind::RetryExhausted)
                    {
                        return Err(InferenceAdapterError::new(
                            InferenceFailureKind::RetryExhausted,
                            format!("after {} retries: {}", attempt + 1, e.detail),
                        ));
                    }
                    return Err(e);
                }
                attempt += 1;
            }
        }
    }
}

pub fn digest_request(request: &DecisionRequest) -> Result<String> {
    hash_json(request)
}

pub fn digest_response_text(raw: &str) -> String {
    crate::hashutil::hash_bytes(raw.as_bytes())
}

pub fn parse_structured_output(
    raw: &str,
) -> std::result::Result<StructuredDecisionOutput, InferenceAdapterError> {
    let trimmed = raw.trim();
    // Tolerate optional markdown fences without treating prose as the contract.
    let json_slice = if let Some(start) = trimmed.find('{') {
        let end = trimmed.rfind('}').ok_or_else(|| {
            InferenceAdapterError::new(
                InferenceFailureKind::MalformedResponse,
                "no closing '}' in model output",
            )
        })?;
        &trimmed[start..=end]
    } else {
        return Err(InferenceAdapterError::new(
            InferenceFailureKind::MalformedResponse,
            "no JSON object in model output",
        ));
    };
    serde_json::from_str(json_slice).map_err(|e| {
        InferenceAdapterError::new(
            InferenceFailureKind::MalformedResponse,
            format!("JSON parse error: {e}"),
        )
    })
}

pub fn inference_err(kind: InferenceFailureKind, detail: impl Into<String>) -> NullwakeError {
    NullwakeError::Inference(format!("{:?}: {}", kind, detail.into()))
}
