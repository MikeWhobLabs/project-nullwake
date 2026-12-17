//! Structured comparison of interchangeable policies under matched conditions (M3B).

use serde::{Deserialize, Serialize};

use crate::action::ActionEventKind;
use crate::output::SimulationResult;
use crate::policy::DecisionOutcomeKind;
use crate::space::Position2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyRunMetrics {
    pub experiment_id: String,
    pub policy_id: String,
    pub final_position: Position2,
    pub goal_completed: bool,
    pub physical_arrival_unix_seconds: Option<i64>,
    pub policy_recognition_unix_seconds: Option<i64>,
    pub distance_traveled_m: f64,
    pub decision_count: usize,
    pub invalid_action_attempts: usize,
    pub action_failures: usize,
    pub simulation_duration_seconds: i64,
    pub wall_clock_inference_ms_total: u64,
    pub token_usage_total: Option<u64>,
    pub final_state_hash: String,
}

impl PolicyRunMetrics {
    pub fn from_result(
        result: &SimulationResult,
        goal: Option<Position2>,
        tolerance_m: f64,
    ) -> Self {
        let agent = result.agents.first();
        let final_position = agent
            .map(|a| a.final_state.position)
            .unwrap_or(Position2::new(0.0, 0.0));
        let goal_completed = goal
            .map(|g| final_position.distance_to(g) <= tolerance_m)
            .unwrap_or(false);

        let physical_arrival_unix_seconds = result
            .decision_log
            .iter()
            .find(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied)
            .and_then(|d| d.physical_event_unix_seconds);

        let policy_recognition_unix_seconds = result
            .decision_log
            .iter()
            .find(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied)
            .map(|d| d.sim_unix_seconds);

        let distance_traveled_m = agent
            .map(|a| {
                let mut dist = 0.0;
                let mut prev = a.initial_state.position;
                for sample in &a.trajectory {
                    dist += prev.distance_to(sample.position);
                    prev = sample.position;
                }
                dist
            })
            .unwrap_or(0.0);

        let invalid_action_attempts = result
            .decision_log
            .iter()
            .filter(|d| {
                d.inference
                    .as_ref()
                    .map(|i| i.failure.is_some())
                    .unwrap_or(false)
                    || d.outcome == DecisionOutcomeKind::PolicyFailed
            })
            .count();

        let action_failures = result
            .action_events
            .iter()
            .filter(|e| e.event == ActionEventKind::Rejected)
            .count();

        let wall_clock_inference_ms_total = result
            .decision_log
            .iter()
            .filter_map(|d| d.inference.as_ref())
            .map(|i| i.wall_clock_latency_ms)
            .sum();

        let token_usage_total = {
            let sum: u64 = result
                .decision_log
                .iter()
                .filter_map(|d| d.inference.as_ref())
                .filter_map(|i| i.token_usage.as_ref())
                .filter_map(|t| t.total_tokens)
                .sum();
            if sum > 0 {
                Some(sum)
            } else {
                None
            }
        };

        let policy_id = result
            .decision_log
            .first()
            .map(|d| d.policy_id.clone())
            .unwrap_or_else(|| "none".into());

        Self {
            experiment_id: result.experiment_id.clone(),
            policy_id,
            final_position,
            goal_completed,
            physical_arrival_unix_seconds,
            policy_recognition_unix_seconds,
            distance_traveled_m,
            decision_count: result.decision_log.len(),
            invalid_action_attempts,
            action_failures,
            simulation_duration_seconds: result.duration_seconds,
            wall_clock_inference_ms_total,
            token_usage_total,
            final_state_hash: result.final_state_hash.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyCompareReport {
    pub left: PolicyRunMetrics,
    pub right: PolicyRunMetrics,
    pub same_final_state_hash: bool,
    pub notes: Vec<String>,
}

impl PolicyCompareReport {
    pub fn compare(
        left: &SimulationResult,
        right: &SimulationResult,
        goal: Option<Position2>,
        tolerance_m: f64,
    ) -> Self {
        let left_m = PolicyRunMetrics::from_result(left, goal, tolerance_m);
        let right_m = PolicyRunMetrics::from_result(right, goal, tolerance_m);
        let mut notes = Vec::new();
        notes.push(
            "Physical outcomes are compared separately from inference wall-clock / tokens.".into(),
        );
        notes.push(
            "Path differences do not imply greater human-likeness or scientific validity.".into(),
        );
        if left_m.simulation_duration_seconds != right_m.simulation_duration_seconds {
            notes.push("simulation durations differ — environments may not be matched".into());
        }
        Self {
            same_final_state_hash: left_m.final_state_hash == right_m.final_state_hash,
            left: left_m,
            right: right_m,
            notes,
        }
    }
}
