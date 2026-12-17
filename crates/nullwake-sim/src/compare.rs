//! Semantic comparison of simulation results (excludes non-semantic metadata).

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::output::{RunBundle, SimulationResult};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompareReport {
    /// True when all semantic fields match (ignoring `experiment_id` labels only).
    pub identical: bool,
    /// True when environment+agent physical world hashes match (ignores config/logs/messages).
    pub physical_state_identical: bool,
    pub left_experiment_id: String,
    pub right_experiment_id: String,
    pub left_final_state_hash: String,
    pub right_final_state_hash: String,
    pub left_config_digest: String,
    pub right_config_digest: String,
    pub left_decision_log_digest: String,
    pub right_decision_log_digest: String,
    pub left_message_events_digest: String,
    pub right_message_events_digest: String,
    pub differences: Vec<String>,
}

impl CompareReport {
    pub fn compare_results(left: &SimulationResult, right: &SimulationResult) -> Self {
        let left_decision_log_digest =
            hash_json(&left.decision_log).unwrap_or_else(|_| "hash-error".into());
        let right_decision_log_digest =
            hash_json(&right.decision_log).unwrap_or_else(|_| "hash-error".into());
        let left_message_events_digest =
            hash_json(&left.message_events).unwrap_or_else(|_| "hash-error".into());
        let right_message_events_digest =
            hash_json(&right.message_events).unwrap_or_else(|_| "hash-error".into());

        let physical_state_identical = left.final_state_hash == right.final_state_hash;
        let mut differences = Vec::new();

        if left.final_state_hash != right.final_state_hash {
            differences.push(format!(
                "final_state_hash: {} vs {}",
                left.final_state_hash, right.final_state_hash
            ));
        }
        if left.config_digest != right.config_digest {
            differences.push(format!(
                "config_digest: {} vs {} (sensing/comms may differ while physical state matches)",
                left.config_digest, right.config_digest
            ));
        }
        if left_decision_log_digest != right_decision_log_digest {
            differences.push(format!(
                "decision_log_digest: {left_decision_log_digest} vs {right_decision_log_digest}"
            ));
        }
        if left_message_events_digest != right_message_events_digest {
            differences.push(format!(
                "message_events_digest: {left_message_events_digest} vs {right_message_events_digest}"
            ));
        }
        if left.message_counts != right.message_counts {
            differences.push(format!(
                "message_counts: {:?} vs {:?}",
                left.message_counts, right.message_counts
            ));
        }
        if left.resource_events != right.resource_events {
            differences.push("resource_events differ".into());
        }
        if left.resource_state != right.resource_state {
            differences.push("resource_state differ".into());
        }
        if left.ticks_completed != right.ticks_completed {
            differences.push(format!(
                "ticks_completed: {} vs {}",
                left.ticks_completed, right.ticks_completed
            ));
        }
        if left.remainder_seconds != right.remainder_seconds {
            differences.push(format!(
                "remainder_seconds: {} vs {}",
                left.remainder_seconds, right.remainder_seconds
            ));
        }
        if left.checkpoints != right.checkpoints {
            differences.push("checkpoints differ".into());
        }
        if left.final_environment != right.final_environment {
            differences.push("final_environment differs".into());
        }
        if left.agents != right.agents {
            differences.push("agents differ".into());
        }
        if left.scripted_actions != right.scripted_actions {
            differences.push("scripted_actions differ".into());
        }
        if left.action_events != right.action_events {
            differences.push("action_events differ".into());
        }
        if left.decision_log != right.decision_log
            && !differences
                .iter()
                .any(|d| d.starts_with("decision_log_digest"))
        {
            differences.push("decision_log differ".into());
        }
        if left.message_events != right.message_events
            && !differences
                .iter()
                .any(|d| d.starts_with("message_events_digest"))
        {
            differences.push("message_events differ".into());
        }

        if physical_state_identical
            && (left.config_digest != right.config_digest
                || left_decision_log_digest != right_decision_log_digest
                || left_message_events_digest != right_message_events_digest)
        {
            differences.push(
                "note: physical_state_identical=true while config/decision/message digests differ"
                    .into(),
            );
        }

        let mut left_sem = left.clone();
        let mut right_sem = right.clone();
        left_sem.experiment_id.clear();
        right_sem.experiment_id.clear();
        let identical = left_sem == right_sem;

        if left.experiment_id != right.experiment_id {
            differences.push(format!(
                "experiment_id: {} vs {}",
                left.experiment_id, right.experiment_id
            ));
        }

        if identical {
            differences.retain(|d| d.starts_with("note:") || d.starts_with("experiment_id:"));
        }

        Self {
            identical,
            physical_state_identical,
            left_experiment_id: left.experiment_id.clone(),
            right_experiment_id: right.experiment_id.clone(),
            left_final_state_hash: left.final_state_hash.clone(),
            right_final_state_hash: right.final_state_hash.clone(),
            left_config_digest: left.config_digest.clone(),
            right_config_digest: right.config_digest.clone(),
            left_decision_log_digest,
            right_decision_log_digest,
            left_message_events_digest,
            right_message_events_digest,
            differences,
        }
    }

    pub fn compare_bundles(left: &RunBundle, right: &RunBundle) -> Self {
        Self::compare_results(left.semantic(), right.semantic())
    }

    pub fn assert_identical(&self) -> Result<()> {
        if self.identical {
            Ok(())
        } else {
            Err(NullwakeError::Validation(format!(
                "results diverge: {}",
                self.differences.join("; ")
            )))
        }
    }
}
