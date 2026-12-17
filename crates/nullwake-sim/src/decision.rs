//! Decision logging, scheduling, and replay validation (M3A/M4A).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::config::{AgentPolicyConfig, ExperimentConfig};
use crate::error::{NullwakeError, Result};
use crate::hashutil::{hash_bytes, hash_json};
use crate::observation::AgentObservation;
use crate::policy::{DecisionOutcomeKind, PolicyActionRequest, POLICY_API_VERSION};

pub const DECISION_SCHEMA_VERSION: &str = "1.2.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionRecord {
    pub schema_version: String,
    /// When the policy ran (`decide` invoked) and declared its outcome.
    pub sim_unix_seconds: i64,
    pub tick: u64,
    pub agent_id: String,
    pub policy_id: String,
    pub policy_version: String,
    pub observation_schema_version: String,
    /// Per-agent contiguous index from 0.
    pub decision_index: u64,
    /// Global total order across all agents (ADR-0008).
    pub order_key: u64,
    pub observation: AgentObservation,
    pub available_actions: Vec<String>,
    pub selected_action: PolicyActionRequest,
    pub outcome: DecisionOutcomeKind,
    pub rationale: String,
    pub observation_digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical_event_unix_seconds: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_observation_unix_seconds: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inference: Option<crate::inference::InferenceProvenance>,
}

impl DecisionRecord {
    pub fn new(
        sim_unix_seconds: i64,
        tick: u64,
        agent_id: impl Into<String>,
        policy_id: impl Into<String>,
        policy_version: impl Into<String>,
        decision_index: u64,
        order_key: u64,
        observation: AgentObservation,
        selected_action: PolicyActionRequest,
        outcome: DecisionOutcomeKind,
        rationale: impl Into<String>,
    ) -> Result<Self> {
        Self::new_with_inference(
            sim_unix_seconds,
            tick,
            agent_id,
            policy_id,
            policy_version,
            decision_index,
            order_key,
            observation,
            selected_action,
            outcome,
            rationale,
            None,
        )
    }

    pub fn new_with_inference(
        sim_unix_seconds: i64,
        tick: u64,
        agent_id: impl Into<String>,
        policy_id: impl Into<String>,
        policy_version: impl Into<String>,
        decision_index: u64,
        order_key: u64,
        observation: AgentObservation,
        selected_action: PolicyActionRequest,
        outcome: DecisionOutcomeKind,
        rationale: impl Into<String>,
        inference: Option<crate::inference::InferenceProvenance>,
    ) -> Result<Self> {
        let observation_digest = hash_json(&observation)?;
        let available_actions = observation
            .available_actions
            .iter()
            .map(|a| match a {
                crate::observation::AvailableActionSpec::Wait => "wait".to_string(),
                crate::observation::AvailableActionSpec::WalkTo => "walk_to".to_string(),
                crate::observation::AvailableActionSpec::Stop => "stop".to_string(),
                crate::observation::AvailableActionSpec::SendMessage => "send_message".to_string(),
                crate::observation::AvailableActionSpec::AcquireResource => {
                    "acquire_resource".to_string()
                }
            })
            .collect();
        let physical_event_unix_seconds = observation
            .last_action_outcome
            .as_ref()
            .map(|o| o.physical_event_unix_seconds);
        let policy_observation_unix_seconds = physical_event_unix_seconds.map(|_| sim_unix_seconds);
        Ok(Self {
            schema_version: DECISION_SCHEMA_VERSION.to_string(),
            sim_unix_seconds,
            tick,
            agent_id: agent_id.into(),
            policy_id: policy_id.into(),
            policy_version: policy_version.into(),
            observation_schema_version: observation.schema_version.clone(),
            decision_index,
            order_key,
            observation,
            available_actions,
            selected_action,
            outcome,
            rationale: rationale.into(),
            observation_digest,
            physical_event_unix_seconds,
            policy_observation_unix_seconds,
            inference,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionLogManifest {
    pub schema_version: String,
    pub decision_count: usize,
    pub log_digest: String,
    pub policy_id: Option<String>,
    pub policy_version: Option<String>,
    pub config_digest: Option<String>,
    /// Agent ids present in the log (sorted).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agent_ids: Vec<String>,
}

impl DecisionLogManifest {
    pub fn from_log(
        decisions: &[DecisionRecord],
        config: Option<&ExperimentConfig>,
    ) -> Result<Self> {
        let bytes = serde_json::to_vec(decisions)?;
        let (policy_id, policy_version) = decisions
            .first()
            .map(|d| (Some(d.policy_id.clone()), Some(d.policy_version.clone())))
            .unwrap_or((None, None));
        let mut agent_ids: Vec<String> = decisions.iter().map(|d| d.agent_id.clone()).collect();
        agent_ids.sort();
        agent_ids.dedup();
        Ok(Self {
            schema_version: DECISION_SCHEMA_VERSION.to_string(),
            decision_count: decisions.len(),
            log_digest: hash_bytes(&bytes),
            policy_id,
            policy_version,
            config_digest: match config {
                Some(c) => Some(hash_json(c)?),
                None => None,
            },
            agent_ids,
        })
    }
}

/// Structural validation of a multi-agent decision log.
pub fn validate_decision_log_structure(decisions: &[DecisionRecord]) -> Result<()> {
    let mut seen_pair = BTreeSet::new();
    let mut next_index: BTreeMap<String, u64> = BTreeMap::new();
    let mut prev_t: Option<i64> = None;
    let mut prev_order: Option<u64> = None;
    let mut seen_agent_ids = BTreeSet::new();

    for (i, d) in decisions.iter().enumerate() {
        if d.agent_id.trim().is_empty() {
            return Err(NullwakeError::DecisionReplay(format!(
                "empty agent_id at log entry {i}"
            )));
        }
        if !seen_pair.insert((d.agent_id.clone(), d.decision_index)) {
            return Err(NullwakeError::DecisionReplay(format!(
                "duplicate decision_index {} for agent '{}' at log entry {i}",
                d.decision_index, d.agent_id
            )));
        }
        let expected = next_index.entry(d.agent_id.clone()).or_insert(0);
        if d.decision_index != *expected {
            return Err(NullwakeError::DecisionReplay(format!(
                "agent '{}' decision_index {} at entry {i}; expected contiguous per-agent index {expected}",
                d.agent_id, d.decision_index
            )));
        }
        *expected += 1;
        seen_agent_ids.insert(d.agent_id.clone());

        if let Some(pt) = prev_t {
            if d.sim_unix_seconds < pt {
                return Err(NullwakeError::DecisionReplay(format!(
                    "out-of-order decision timestamps: {pt} then {}",
                    d.sim_unix_seconds
                )));
            }
        }
        if let Some(po) = prev_order {
            if d.order_key <= po {
                return Err(NullwakeError::DecisionReplay(format!(
                    "non-increasing order_key {} at log entry {i}",
                    d.order_key
                )));
            }
        }
        // Same timestamp: agent_id order must match global order_key sequence.
        if let Some(pt) = prev_t {
            if d.sim_unix_seconds == pt && i > 0 {
                let prev = &decisions[i - 1];
                if d.agent_id < prev.agent_id {
                    return Err(NullwakeError::DecisionReplay(format!(
                        "reordered simultaneous decisions at t={}: '{}' before '{}'",
                        d.sim_unix_seconds, prev.agent_id, d.agent_id
                    )));
                }
            }
        }
        let recomputed = hash_json(&d.observation)?;
        if recomputed != d.observation_digest {
            return Err(NullwakeError::DecisionReplay(format!(
                "corrupted observation_digest at agent '{}' decision_index {}",
                d.agent_id, d.decision_index
            )));
        }
        // Observation must not claim another agent's identity.
        if d.observation.agent_id != d.agent_id {
            return Err(NullwakeError::DecisionReplay(format!(
                "observation agent_id '{}' != decision agent_id '{}' (cross-agent leak)",
                d.observation.agent_id, d.agent_id
            )));
        }
        prev_t = Some(d.sim_unix_seconds);
        prev_order = Some(d.order_key);
    }
    Ok(())
}

pub fn validate_decision_log_against_config(
    decisions: &[DecisionRecord],
    config: &ExperimentConfig,
) -> Result<()> {
    validate_decision_log_structure(decisions)?;
    let start = config.simulation.start_unix_seconds;
    let end = start + config.simulation.duration_seconds;

    let agents: BTreeMap<&str, &crate::config::AgentConfig> = config
        .agents
        .iter()
        .map(|a| (a.agent_id.as_str(), a))
        .collect();

    let policy_agents: Vec<_> = config
        .agents
        .iter()
        .filter(|a| a.policy.is_some())
        .collect();
    if !decisions.is_empty() && policy_agents.is_empty() {
        return Err(NullwakeError::DecisionReplay(
            "incompatible configuration: decision log present but config has no agent policy"
                .into(),
        ));
    }

    for d in decisions {
        if d.sim_unix_seconds < start || d.sim_unix_seconds > end {
            return Err(NullwakeError::DecisionReplay(format!(
                "invalid decision timestamp {}: outside simulation window [{start}, {end}]",
                d.sim_unix_seconds
            )));
        }
        let Some(agent) = agents.get(d.agent_id.as_str()) else {
            return Err(NullwakeError::DecisionReplay(format!(
                "agent_id '{}' not present in experiment config (cross-agent substitution)",
                d.agent_id
            )));
        };
        match &agent.policy {
            Some(
                AgentPolicyConfig::GoalSeek {
                    policy_id,
                    policy_version,
                    ..
                }
                | AgentPolicyConfig::ExternalLlm {
                    policy_id,
                    policy_version,
                    ..
                }
                | AgentPolicyConfig::Informant {
                    policy_id,
                    policy_version,
                    ..
                }
                | AgentPolicyConfig::LocationInformed {
                    policy_id,
                    policy_version,
                    ..
                }
                | AgentPolicyConfig::ResourceSeeker {
                    policy_id,
                    policy_version,
                    ..
                }
                | AgentPolicyConfig::CacheExpedition {
                    policy_id,
                    policy_version,
                    ..
                },
            ) => {
                if &d.policy_id != policy_id {
                    return Err(NullwakeError::DecisionReplay(format!(
                        "policy_id mismatch for '{}': log has '{}', config expects '{policy_id}'",
                        d.agent_id, d.policy_id
                    )));
                }
                if &d.policy_version != policy_version {
                    return Err(NullwakeError::DecisionReplay(format!(
                        "policy_version mismatch for '{}': log has '{}', config expects '{policy_version}'",
                        d.agent_id, d.policy_version
                    )));
                }
            }
            None => {
                return Err(NullwakeError::DecisionReplay(format!(
                    "decision for agent '{}' but config has no policy for that agent",
                    d.agent_id
                )));
            }
        }
        if let crate::policy::PolicyActionRequest::AcquireResource {
            resource_id,
            quantity,
        } = &d.selected_action
        {
            if resource_id.trim().is_empty() {
                return Err(NullwakeError::DecisionReplay(
                    "acquire_resource with empty resource_id".into(),
                ));
            }
            if *quantity == 0 {
                return Err(NullwakeError::DecisionReplay(
                    "acquire_resource quantity must be positive".into(),
                ));
            }
            if !config
                .resources
                .iter()
                .any(|r| r.resource_id == *resource_id)
            {
                return Err(NullwakeError::DecisionReplay(format!(
                    "acquire_resource unknown resource_id '{resource_id}'"
                )));
            }
        }
        // Cross-recipient message substitution in recorded send actions.
        if let crate::policy::PolicyActionRequest::SendMessage {
            recipient_id,
            payload,
            ..
        } = &d.selected_action
        {
            if recipient_id.trim().is_empty() {
                return Err(NullwakeError::DecisionReplay(
                    "send_message with empty recipient_id".into(),
                ));
            }
            if let Err(e) = payload.validate() {
                return Err(NullwakeError::DecisionReplay(format!(
                    "send_message payload invalid: {e}"
                )));
            }
        }
    }
    Ok(())
}

pub fn verify_decision_log_manifest(
    decisions: &[DecisionRecord],
    trusted: &DecisionLogManifest,
) -> Result<()> {
    let current = DecisionLogManifest::from_log(decisions, None)?;
    if current.log_digest != trusted.log_digest {
        return Err(NullwakeError::DecisionReplay(format!(
            "decision log digest mismatch: got {}, trusted {}",
            current.log_digest, trusted.log_digest
        )));
    }
    if current.decision_count != trusted.decision_count {
        return Err(NullwakeError::DecisionReplay(
            "decision log count mismatch versus trusted manifest".into(),
        ));
    }
    if current.agent_ids != trusted.agent_ids {
        return Err(NullwakeError::DecisionReplay(
            "decision log agent_ids mismatch versus trusted manifest".into(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct DecisionSchedule {
    times: Vec<i64>,
}

impl DecisionSchedule {
    pub fn new(initial: impl IntoIterator<Item = i64>) -> Self {
        let mut times: Vec<i64> = initial.into_iter().collect();
        times.sort_unstable();
        times.dedup();
        Self { times }
    }

    pub fn push(&mut self, t: i64) {
        if let Err(idx) = self.times.binary_search(&t) {
            self.times.insert(idx, t);
        }
    }

    pub fn next_after(&self, after: i64, until: i64) -> Option<i64> {
        self.times
            .iter()
            .copied()
            .find(|&t| t > after && t <= until)
    }

    pub fn contains(&self, t: i64) -> bool {
        self.times.binary_search(&t).is_ok()
    }

    pub fn remove(&mut self, t: i64) {
        if let Ok(idx) = self.times.binary_search(&t) {
            self.times.remove(idx);
        }
    }
}

pub fn policy_api_version() -> &'static str {
    POLICY_API_VERSION
}
