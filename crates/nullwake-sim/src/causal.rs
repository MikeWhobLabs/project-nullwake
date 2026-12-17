//! Descriptive factorial causal comparison for integrated M4D experiments.
//!
//! Contrasts are deterministic synthetic measurements — not statistical inference.
//! No p-values or confidence intervals.

use serde::{Deserialize, Serialize};

use crate::hashutil::hash_json;
use crate::output::SimulationResult;
use crate::policy::{DecisionOutcomeKind, PolicyActionRequest};
use crate::resource::AllocationOutcome;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentOutcomeMetrics {
    pub agent_id: String,
    pub initial_known: bool,
    pub information_received: bool,
    pub information_unix_seconds: Option<i64>,
    pub decision_count: usize,
    pub travel_distance_m: f64,
    pub physical_arrival_unix_seconds: Option<i64>,
    pub acquire_attempts: usize,
    pub successful_allocations: u64,
    pub failed_allocations: usize,
    pub final_phase_hint: Option<String>,
    pub goal_satisfied: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupOutcomeMetrics {
    pub total_allocated: u64,
    pub remaining_quantity: u64,
    pub competing_acquire_requests: usize,
    pub simultaneous_contention_events: usize,
    pub total_travel_distance_m: f64,
    pub total_decision_count: usize,
    pub messages_sent: usize,
    pub messages_delivered: usize,
    pub final_state_hash: String,
    pub config_digest: String,
    pub decision_log_digest: String,
    pub message_events_digest: String,
    pub resource_events_digest: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConditionMetrics {
    pub condition_id: String,
    pub communication_enabled: bool,
    pub initial_supply: u64,
    pub agents: Vec<AgentOutcomeMetrics>,
    pub group: GroupOutcomeMetrics,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactorialContrast {
    pub metric: String,
    /// (Y_D - Y_C) - (Y_B - Y_A) when communication×supply interaction is defined.
    pub interaction: f64,
    pub delta_comms_at_supply_1: f64,
    pub delta_comms_at_supply_2: f64,
    pub delta_supply_at_comms_off: f64,
    pub delta_supply_at_comms_on: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CausalCompareReport {
    pub schema_version: String,
    pub conditions: Vec<ConditionMetrics>,
    pub contrasts: Vec<FactorialContrast>,
    pub changed_variables: Vec<String>,
    pub held_constant: Vec<String>,
    pub modeled_mechanisms: Vec<String>,
    pub absent_mechanisms: Vec<String>,
    pub supported_conclusions: Vec<String>,
    pub unsupported_conclusions: Vec<String>,
    pub interpretation: String,
}

pub const CAUSAL_REPORT_SCHEMA_VERSION: &str = "1.0.0";

impl CausalCompareReport {
    /// Build metrics for one run. `initial_known` maps agent_id → configured knowledge.
    pub fn metrics_for(
        condition_id: impl Into<String>,
        communication_enabled: bool,
        initial_supply: u64,
        result: &SimulationResult,
        initial_known: &[(String, bool)],
    ) -> ConditionMetrics {
        let known_map: std::collections::BTreeMap<_, _> = initial_known.iter().cloned().collect();
        let mut agents = Vec::new();
        for ar in &result.agents {
            let id = &ar.agent_id;
            let initial = *known_map.get(id).unwrap_or(&false);
            let decisions: Vec<_> = result
                .decision_log
                .iter()
                .filter(|d| &d.agent_id == id)
                .collect();
            // First time an initially uninformed agent sees a location_report or resource.
            let information_unix_seconds = if initial {
                None
            } else {
                decisions.iter().find_map(|d| {
                    let inbox_hit = d.observation.inbox.iter().any(|m| {
                        matches!(
                            m.payload,
                            crate::message::MessagePayload::LocationReport { .. }
                        )
                    });
                    let res_hit = !d.observation.resources.is_empty();
                    if inbox_hit || res_hit {
                        Some(d.sim_unix_seconds)
                    } else {
                        None
                    }
                })
            };
            let information_received = information_unix_seconds.is_some();
            let travel = trajectory_length(&ar.trajectory);
            let arrival = decisions.iter().find_map(|d| {
                if d.rationale.contains("phase=acquiring")
                    || matches!(
                        d.selected_action,
                        PolicyActionRequest::AcquireResource { .. }
                    )
                {
                    Some(d.sim_unix_seconds)
                } else {
                    None
                }
            });
            let acquire_attempts = decisions
                .iter()
                .filter(|d| {
                    matches!(
                        d.selected_action,
                        PolicyActionRequest::AcquireResource { .. }
                    )
                })
                .count();
            let successful_allocations = result
                .resource_state
                .allocations
                .iter()
                .filter(|a| &a.agent_id == id)
                .map(|a| a.quantity)
                .sum();
            let failed_allocations = result
                .resource_events
                .iter()
                .filter(|e| &e.agent_id == id && e.outcome == AllocationOutcome::Rejected)
                .count();
            let final_phase_hint = decisions.last().and_then(|d| {
                d.rationale
                    .strip_prefix("phase=")
                    .and_then(|rest| rest.split(':').next())
                    .map(|s| s.trim().to_string())
                    .or_else(|| {
                        d.rationale.find("phase=").map(|i| {
                            d.rationale[i + 6..]
                                .split(|c: char| c == ':' || c == ' ')
                                .next()
                                .unwrap_or("")
                                .to_string()
                        })
                    })
            });
            let goal_satisfied = decisions
                .iter()
                .any(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied);
            agents.push(AgentOutcomeMetrics {
                agent_id: id.clone(),
                initial_known: initial,
                information_received,
                information_unix_seconds,
                decision_count: decisions.len(),
                travel_distance_m: travel,
                physical_arrival_unix_seconds: arrival,
                acquire_attempts,
                successful_allocations,
                failed_allocations,
                final_phase_hint,
                goal_satisfied,
            });
        }
        agents.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));

        let total_allocated: u64 = result
            .resource_state
            .allocations
            .iter()
            .map(|a| a.quantity)
            .sum();
        let remaining = result
            .resource_state
            .resources
            .first()
            .map(|r| r.available_quantity)
            .unwrap_or(0);
        let mut by_t: std::collections::BTreeMap<i64, usize> = std::collections::BTreeMap::new();
        for e in &result.resource_events {
            if matches!(
                e.outcome,
                AllocationOutcome::Allocated | AllocationOutcome::Rejected
            ) {
                *by_t.entry(e.sim_unix_seconds).or_default() += 1;
            }
        }
        let simultaneous_contention_events = by_t.values().filter(|&&c| c >= 2).count();
        let competing_acquire_requests = result
            .resource_events
            .iter()
            .filter(|e| e.requested_quantity > 0)
            .count();
        let total_travel_distance_m = agents.iter().map(|a| a.travel_distance_m).sum();
        let total_decision_count = agents.iter().map(|a| a.decision_count).sum();

        ConditionMetrics {
            condition_id: condition_id.into(),
            communication_enabled,
            initial_supply,
            agents,
            group: GroupOutcomeMetrics {
                total_allocated,
                remaining_quantity: remaining,
                competing_acquire_requests,
                simultaneous_contention_events,
                total_travel_distance_m,
                total_decision_count,
                messages_sent: result.message_counts.sent,
                messages_delivered: result.message_counts.delivered,
                final_state_hash: result.final_state_hash.clone(),
                config_digest: result.config_digest.clone(),
                decision_log_digest: hash_json(&result.decision_log)
                    .unwrap_or_else(|_| "hash-error".into()),
                message_events_digest: hash_json(&result.message_events)
                    .unwrap_or_else(|_| "hash-error".into()),
                resource_events_digest: hash_json(&result.resource_events)
                    .unwrap_or_else(|_| "hash-error".into()),
            },
        }
    }

    /// Conditions must be A,B,C,D in that semantic order (or labeled).
    pub fn from_factorial(
        a: ConditionMetrics,
        b: ConditionMetrics,
        c: ConditionMetrics,
        d: ConditionMetrics,
    ) -> Self {
        let pick = |m: &ConditionMetrics, f: fn(&ConditionMetrics) -> f64| f(m);
        let total_alloc = |m: &ConditionMetrics| m.group.total_allocated as f64;
        let travel = |m: &ConditionMetrics| m.group.total_travel_distance_m;
        let decisions = |m: &ConditionMetrics| m.group.total_decision_count as f64;
        let contention = |m: &ConditionMetrics| m.group.simultaneous_contention_events as f64;
        let b_alloc = |m: &ConditionMetrics| {
            m.agents
                .iter()
                .find(|a| a.agent_id == "agent-b")
                .map(|a| a.successful_allocations as f64)
                .unwrap_or(0.0)
        };
        let a_alloc = |m: &ConditionMetrics| {
            m.agents
                .iter()
                .find(|a| a.agent_id == "agent-a")
                .map(|a| a.successful_allocations as f64)
                .unwrap_or(0.0)
        };
        let msgs = |m: &ConditionMetrics| m.group.messages_delivered as f64;

        let contrast = |name: &str, f: fn(&ConditionMetrics) -> f64| {
            let ya = pick(&a, f);
            let yb = pick(&b, f);
            let yc = pick(&c, f);
            let yd = pick(&d, f);
            FactorialContrast {
                metric: name.into(),
                interaction: (yd - yc) - (yb - ya),
                delta_comms_at_supply_1: yb - ya,
                delta_comms_at_supply_2: yd - yc,
                delta_supply_at_comms_off: yc - ya,
                delta_supply_at_comms_on: yd - yb,
            }
        };

        let contrasts = vec![
            contrast("total_allocated", total_alloc),
            contrast("agent_a_allocated", a_alloc),
            contrast("agent_b_allocated", b_alloc),
            contrast("total_travel_distance_m", travel),
            contrast("total_decision_count", decisions),
            contrast("simultaneous_contention_events", contention),
            contrast("messages_delivered", msgs),
        ];

        let b_got_info = b
            .agents
            .iter()
            .find(|x| x.agent_id == "agent-b")
            .map(|x| x.information_received)
            .unwrap_or(false);
        let a_got_info_off = a
            .agents
            .iter()
            .find(|x| x.agent_id == "agent-b")
            .map(|x| x.information_received)
            .unwrap_or(false);

        let mut supported = vec![
            "Communication availability and initial supply were the manipulated factors.".into(),
            "Allocations were produced by the documented resource resolver and arbitration.".into(),
        ];
        if b_got_info && !a_got_info_off {
            supported.push(
                "Enabling communication transferred cache location to agent-b under matched sensing-off conditions."
                    .into(),
            );
        }
        if d.group.total_allocated >= 2 {
            supported.push(
                "With communication and supply=2, both agents can acquire when timing permits."
                    .into(),
            );
        }
        if b.group.total_allocated <= 1 {
            supported.push(
                "With supply=1, total allocation never exceeds one unit (conservation).".into(),
            );
        }

        Self {
            schema_version: CAUSAL_REPORT_SCHEMA_VERSION.into(),
            conditions: vec![a, b, c, d],
            contrasts,
            changed_variables: vec![
                "communication.enabled".into(),
                "resources[0].initial_quantity".into(),
            ],
            held_constant: vec![
                "agent initial positions".into(),
                "walk_speed_m_s".into(),
                "policy kind/version (cache_expedition)".into(),
                "resource location / radii".into(),
                "sensing.enabled=false".into(),
                "seed / duration / time_step".into(),
                "arbitration rule (ascending agent_id)".into(),
            ],
            modeled_mechanisms: vec![
                "structured location_report messaging".into(),
                "deterministic navigation".into(),
                "shared-resource all-or-nothing acquisition".into(),
                "pre-decision snapshot isolation".into(),
            ],
            absent_mechanisms: vec![
                "collisions / physical blocking".into(),
                "trust / persuasion / leadership".into(),
                "physiology / survival utility".into(),
                "statistical sampling noise".into(),
            ],
            supported_conclusions: supported,
            unsupported_conclusions: vec![
                "Claims about human behavioral realism".into(),
                "Welfare, survival, or moral outcomes".into(),
                "Statistical significance of contrasts".into(),
                "Causal effects of unmodeled social processes".into(),
            ],
            interpretation: "Descriptive 2×2 contrasts attribute outcome differences to communication availability and supply under an identical cache_expedition policy. Interaction = (D−C)−(B−A). Agent-b allocations rising when communication is enabled (sensing off) indicate information transfer, not privileged knowledge.".into(),
        }
    }
}

fn trajectory_length(traj: &[crate::agent::TrajectorySample]) -> f64 {
    let mut sum = 0.0;
    for w in traj.windows(2) {
        sum += w[0].position.distance_to(w[1].position);
    }
    sum
}
