//! OpenAI-compatible HTTP adapter (Ollama, LM Studio, etc.).
//!
//! Enabled only with the `live-inference` feature. Not used by CI.
//!
//! # Cancellation
//!
//! `CancelFlag` is checked **before** sending and **after** the blocking
//! `ureq` call returns. An in-flight HTTP request cannot be aborted mid-transfer
//! by this flag — `ureq` has no cooperative cancel on the blocking path.
//! Bound total wait with `timeout_ms` instead. Claiming "immediate cancel of
//! active sockets" would be a lie.

use std::time::Instant;

use serde::Deserialize;
use serde_json::json;

use super::{
    CancelFlag, DecisionRequest, InferenceAdapter, InferenceAdapterConfig, InferenceAdapterError,
    InferenceFailureKind, InferenceResponse, TokenUsage,
};

pub struct OpenAiCompatibleAdapter {
    pub endpoint: String,
    pub api_key: Option<String>,
    pub config: InferenceAdapterConfig,
}

impl OpenAiCompatibleAdapter {
    pub fn new(
        endpoint: impl Into<String>,
        model_id: impl Into<String>,
        timeout_ms: u64,
        api_key: Option<String>,
    ) -> Self {
        let model_id = model_id.into();
        Self {
            endpoint: endpoint.into(),
            api_key,
            config: InferenceAdapterConfig {
                provider_id: "openai_compatible".into(),
                model_id,
                timeout_ms,
                max_retries: 0,
            },
        }
    }
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    choices: Option<Vec<ChatChoice>>,
    usage: Option<UsageBody>,
    error: Option<ErrorBody>,
}

#[derive(Debug, Deserialize)]
struct ChatChoice {
    message: Option<ChatMessage>,
}

#[derive(Debug, Deserialize)]
struct ChatMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UsageBody {
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    total_tokens: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    message: Option<String>,
}

impl InferenceAdapter for OpenAiCompatibleAdapter {
    fn provider_id(&self) -> &str {
        &self.config.provider_id
    }

    fn model_id(&self) -> &str {
        &self.config.model_id
    }

    fn infer(
        &mut self,
        request: &DecisionRequest,
        cancel: &CancelFlag,
    ) -> Result<InferenceResponse, InferenceAdapterError> {
        if cancel.is_cancelled() {
            return Err(InferenceAdapterError::new(
                InferenceFailureKind::Cancelled,
                "cancelled before HTTP request",
            ));
        }

        let user_content = format!(
            "{}\n\nObservation JSON:\n{}\n\nRequest id (echo in response): {}\n\n{}",
            request.profile_prompt,
            serde_json::to_string_pretty(&request.observation).unwrap_or_default(),
            request.request_id,
            request.output_schema_hint
        );

        let body = json!({
            "model": self.config.model_id,
            "messages": [
                { "role": "system", "content": request.system_prompt },
                { "role": "user", "content": user_content }
            ],
            "temperature": 0.0
        });

        let started = Instant::now();
        let timeout = std::time::Duration::from_millis(self.config.timeout_ms.max(1));
        let agent = ureq::AgentBuilder::new().timeout(timeout).build();

        let mut req = agent.post(&self.endpoint);
        if let Some(key) = &self.api_key {
            if !key.is_empty() {
                req = req.set("Authorization", &format!("Bearer {key}"));
            }
        }
        req = req.set("Content-Type", "application/json");

        let result = req.send_json(&body);
        let latency = started.elapsed().as_millis() as u64;

        if cancel.is_cancelled() {
            return Err(InferenceAdapterError::new(
                InferenceFailureKind::Cancelled,
                "cancelled after HTTP request",
            ));
        }

        match result {
            Ok(resp) => {
                let status = resp.status();
                let text = resp.into_string().map_err(|e| {
                    InferenceAdapterError::new(
                        InferenceFailureKind::ProviderError,
                        format!("read body failed: {e}"),
                    )
                })?;
                if !(200..300).contains(&status) {
                    return Err(classify_http_error(status, &text));
                }
                let parsed: ChatCompletionResponse = serde_json::from_str(&text).map_err(|e| {
                    InferenceAdapterError::new(
                        InferenceFailureKind::MalformedResponse,
                        format!("provider envelope parse error: {e}"),
                    )
                })?;
                if let Some(err) = parsed.error {
                    return Err(InferenceAdapterError::new(
                        InferenceFailureKind::ProviderError,
                        err.message.unwrap_or_else(|| "provider error".into()),
                    ));
                }
                let content = parsed
                    .choices
                    .as_ref()
                    .and_then(|c| c.first())
                    .and_then(|c| c.message.as_ref())
                    .and_then(|m| m.content.clone())
                    .ok_or_else(|| {
                        InferenceAdapterError::new(
                            InferenceFailureKind::MalformedResponse,
                            "missing choices[0].message.content",
                        )
                    })?;
                Ok(InferenceResponse {
                    raw_text: content,
                    parsed: None,
                    token_usage: parsed.usage.map(|u| TokenUsage {
                        prompt_tokens: u.prompt_tokens,
                        completion_tokens: u.completion_tokens,
                        total_tokens: u.total_tokens,
                    }),
                    wall_clock_latency_ms: latency,
                    provider_id: self.config.provider_id.clone(),
                    model_id: self.config.model_id.clone(),
                })
            }
            Err(ureq::Error::Status(code, resp)) => {
                let body = resp.into_string().unwrap_or_default();
                Err(classify_http_error(code, &body))
            }
            Err(ureq::Error::Transport(t)) => {
                let msg = t.to_string();
                if msg.to_lowercase().contains("timed out")
                    || msg.to_lowercase().contains("timeout")
                {
                    Err(InferenceAdapterError::new(
                        InferenceFailureKind::Timeout,
                        msg,
                    ))
                } else {
                    Err(InferenceAdapterError::new(
                        InferenceFailureKind::ProviderUnavailable,
                        msg,
                    ))
                }
            }
        }
    }
}

fn classify_http_error(status: u16, body: &str) -> InferenceAdapterError {
    match status {
        408 | 504 => InferenceAdapterError::new(InferenceFailureKind::Timeout, body),
        401 | 403 => InferenceAdapterError::new(
            InferenceFailureKind::UnsupportedCapability,
            format!("auth/capability HTTP {status}: {body}"),
        ),
        404 | 501 => InferenceAdapterError::new(
            InferenceFailureKind::UnsupportedCapability,
            format!("HTTP {status}: {body}"),
        ),
        429 | 500 | 502 | 503 => InferenceAdapterError::new(
            InferenceFailureKind::ProviderError,
            format!("HTTP {status}: {body}"),
        ),
        _ => InferenceAdapterError::new(
            InferenceFailureKind::ProviderUnavailable,
            format!("HTTP {status}: {body}"),
        ),
    }
}
