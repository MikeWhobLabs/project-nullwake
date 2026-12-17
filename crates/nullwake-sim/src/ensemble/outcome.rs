//! Narrow versioned outcome schema for M6C synthetic resource ensembles.

use serde::{Deserialize, Serialize};

use crate::causal::CausalCompareReport;
use crate::error::Result;
use crate::hashutil::hash_json;
use crate::output::SimulationResult;
use crate::resource::AllocationOutcome;
use crate::space::Position2;

pub const OUTCOME_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentOutcome {
    pub agent_id: String,
    pub arrival_unix_seconds: Option<i64>,
    pub ideal_arrival_seconds: Option<f64>,
    pub scheduled_arrival_unix_seconds: Option<i64>,
    pub quantization_delay_seconds: Option<f64>,
    pub travel_distance_m: f64,
    pub acquire_attempts: usize,
    pub allocated_quantity: u64,
    pub acquisition_outcome: Option<AllocationOutcome>,
    pub final_position: Position2,
    pub final_policy_phase_hint: Option<String>,
    pub information_received: bool,
    pub decision_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupOutcome {
    pub total_allocated: u64,
    pub remaining_quantity: u64,
    pub resource_contention_events: usize,
    pub simultaneous_allocation_requests: usize,
    pub agents_reaching_cache: usize,
    pub agents_receiving_information: usize,
    pub decision_count: usize,
    pub messages_delivered: u64,
    pub final_state_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnsembleOutcome {
    pub schema_version: String,
    pub scenario_id: String,
    pub agents: Vec<AgentOutcome>,
    pub group: GroupOutcome,
    pub categorical: CategoricalResourceOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CategoricalResourceOutcome {
    AgentAWins,
    AgentBWins,
    BothAcquire,
    NeitherAcquires,
    Other,
}

impl EnsembleOutcome {
    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.digest = None;
        hash_json(&c)
    }
}

fn trajectory_length(traj: &[crate::agent::TrajectorySample]) -> f64 {
    let mut d = 0.0;
    for w in traj.windows(2) {
        d += w[0].position.distance_to(w[1].position);
    }
    d
}

pub fn extract_outcomes(
    scenario_id: &str,
    result: &SimulationResult,
    walk_speeds: &[(String, f64)],
    initial_positions: &[(String, Position2)],
    cache_pos: Option<Position2>,
    initial_known: &[(String, bool)],
) -> Result<EnsembleOutcome> {
    let metrics = CausalCompareReport::metrics_for("m6c", false, 0, result, initial_known);
    let mut agents = Vec::new();
    for am in &metrics.agents {
        let speed = walk_speeds
            .iter()
            .find(|(id, _)| id == &am.agent_id)
            .map(|(_, s)| *s)
            .unwrap_or(1.0);
        let init = initial_positions
            .iter()
            .find(|(id, _)| id == &am.agent_id)
            .map(|(_, p)| *p);
        let ideal = match (init, cache_pos) {
            (Some(p0), Some(c)) if speed > 0.0 => Some(p0.distance_to(c) / speed),
            _ => None,
        };
        let scheduled = am.physical_arrival_unix_seconds;
        let qdelay = match (ideal, scheduled) {
            (Some(ideal_t), Some(sched)) => Some(sched as f64 - ideal_t),
            _ => None,
        };
        let ar = result
            .agents
            .iter()
            .find(|a| a.agent_id == am.agent_id)
            .unwrap();
        let final_pos = ar
            .trajectory
            .last()
            .map(|s| s.position)
            .unwrap_or(Position2::new(0.0, 0.0));
        let acquisition_outcome = result
            .resource_events
            .iter()
            .filter(|e| e.agent_id == am.agent_id)
            .map(|e| e.outcome)
            .next();
        agents.push(AgentOutcome {
            agent_id: am.agent_id.clone(),
            arrival_unix_seconds: scheduled,
            ideal_arrival_seconds: ideal,
            scheduled_arrival_unix_seconds: scheduled,
            quantization_delay_seconds: qdelay,
            travel_distance_m: trajectory_length(&ar.trajectory),
            acquire_attempts: am.acquire_attempts,
            allocated_quantity: am.successful_allocations,
            acquisition_outcome,
            final_position: final_pos,
            final_policy_phase_hint: am.final_phase_hint.clone(),
            information_received: am.information_received,
            decision_count: am.decision_count,
        });
    }
    agents.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));

    let a_alloc = agents
        .iter()
        .find(|a| a.agent_id == "agent-a")
        .map(|a| a.allocated_quantity)
        .unwrap_or(0);
    let b_alloc = agents
        .iter()
        .find(|a| a.agent_id == "agent-b")
        .map(|a| a.allocated_quantity)
        .unwrap_or(0);
    let categorical = match (a_alloc > 0, b_alloc > 0) {
        (true, false) => CategoricalResourceOutcome::AgentAWins,
        (false, true) => CategoricalResourceOutcome::AgentBWins,
        (true, true) => CategoricalResourceOutcome::BothAcquire,
        (false, false) => CategoricalResourceOutcome::NeitherAcquires,
    };

    let agents_reaching = agents
        .iter()
        .filter(|a| a.arrival_unix_seconds.is_some() || a.acquire_attempts > 0)
        .count();
    let agents_info = agents.iter().filter(|a| a.information_received).count();

    let mut out = EnsembleOutcome {
        schema_version: OUTCOME_SCHEMA_VERSION.into(),
        scenario_id: scenario_id.into(),
        agents,
        group: GroupOutcome {
            total_allocated: metrics.group.total_allocated,
            remaining_quantity: metrics.group.remaining_quantity,
            resource_contention_events: metrics.group.simultaneous_contention_events,
            simultaneous_allocation_requests: metrics.group.simultaneous_contention_events,
            agents_reaching_cache: agents_reaching,
            agents_receiving_information: agents_info,
            decision_count: metrics.group.total_decision_count,
            messages_delivered: metrics.group.messages_delivered as u64,
            final_state_hash: result.final_state_hash.clone(),
        },
        categorical,
        digest: None,
    };
    out.digest = Some(out.compute_digest()?);
    Ok(out)
}
