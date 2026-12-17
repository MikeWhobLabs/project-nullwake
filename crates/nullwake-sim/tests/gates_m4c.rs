//! M4C acceptance gates A–P + experiments 001–008.

use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::decision::DecisionLogManifest;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::error::NullwakeError;
use nullwake_sim::policy::PolicyActionRequest;
use nullwake_sim::resource::{AllocationOutcome, RejectionReason};
use std::path::PathBuf;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("configs/examples")
}

fn load(name: &str) -> ExperimentConfig {
    let path = examples_dir().join(name);
    ExperimentConfig::load_toml(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[allow(clippy::needless_lifetimes)] // Explicit lifetime annotation preserved from upstream gate
fn alloc_for<'a>(
    r: &'a nullwake_sim::output::SimulationResult,
    agent: &str,
    resource: &str,
) -> u64 {
    r.resource_state
        .allocations
        .iter()
        .find(|a| a.agent_id == agent && a.resource_id == resource)
        .map(|a| a.quantity)
        .unwrap_or(0)
}

fn available(r: &nullwake_sim::output::SimulationResult, resource: &str) -> u64 {
    r.resource_state
        .resources
        .iter()
        .find(|x| x.resource_id == resource)
        .map(|x| x.available_quantity)
        .unwrap_or(0)
}

#[test]
fn gate_a_previous_suites_compatible() {
    assert!(SimulationEngine::run(&load("synthetic_flat_env.toml")).is_ok());
    assert!(SimulationEngine::run(&load("m4a_exp001_independent_nav.toml")).is_ok());
    assert!(SimulationEngine::run(&load("m4b_exp004_info_transfer.toml")).is_ok());
}

#[test]
fn gate_b_exp001_single_acquire() {
    let r = SimulationEngine::run(&load("m4c_exp001_single_acquire.toml")).unwrap();
    assert_eq!(available(&r, "cache-1"), 2);
    assert_eq!(alloc_for(&r, "agent-a", "cache-1"), 1);
    assert!(r.resource_events.iter().any(|e| {
        e.agent_id == "agent-a"
            && e.outcome == AllocationOutcome::Allocated
            && e.allocated_quantity == 1
    }));
}

#[test]
fn gate_c_resource_observation_visibility() {
    let r = SimulationEngine::run(&load("m4c_exp004_out_of_range.toml")).unwrap();
    // Observation radius 100 → visible even when out of interaction range.
    let d0 = r
        .decision_log
        .iter()
        .find(|d| d.agent_id == "agent-a" && d.sim_unix_seconds == 0)
        .unwrap();
    assert!(!d0.observation.resources.is_empty());
    assert!(d0
        .observation
        .resources
        .iter()
        .all(|res| res.resource_id == "cache-1"));
    // No intentions / pending requests exposed.
    let json = serde_json::to_string(&d0.observation).unwrap();
    assert!(!json.contains("pending"));
    assert!(!json.contains("policy_state"));
}

#[test]
fn gate_d_policy_cannot_mutate_directly() {
    // AcquireResource goes through ResourceWorld only; available declines only via events.
    let r = SimulationEngine::run(&load("m4c_exp001_single_acquire.toml")).unwrap();
    let initial = r.resource_state.resources[0].initial_quantity;
    let avail = r.resource_state.resources[0].available_quantity;
    let allocated: u64 = r
        .resource_state
        .allocations
        .iter()
        .map(|a| a.quantity)
        .sum();
    assert_eq!(initial, avail + allocated);
}

#[test]
fn gate_e_same_t_snapshot_isolation() {
    let r = SimulationEngine::run(&load("m4c_exp002_contention.toml")).unwrap();
    let at0: Vec<_> = r
        .decision_log
        .iter()
        .filter(|d| d.sim_unix_seconds == 0)
        .collect();
    assert_eq!(at0.len(), 2);
    // Both saw available=1 before same-T allocation.
    for d in &at0 {
        let q = d.observation.resources[0].available_quantity;
        assert_eq!(q, 1, "same-T obs must not see peer acquisition");
    }
}

#[test]
fn gate_f_exp004_proximity_and_quantity() {
    let r = SimulationEngine::run(&load("m4c_exp004_out_of_range.toml")).unwrap();
    assert_eq!(available(&r, "cache-1"), 5);
    assert_eq!(alloc_for(&r, "agent-a", "cache-1"), 0);
    assert!(r.resource_events.iter().any(|e| {
        e.outcome == AllocationOutcome::Rejected
            && e.rejection_reason == Some(RejectionReason::OutOfRange)
    }));
}

#[test]
fn gate_g_exp008_conservation() {
    let r = SimulationEngine::run(&load("m4c_exp008_conservation.toml")).unwrap();
    let res = &r.resource_state.resources[0];
    let allocated: u64 = r
        .resource_state
        .allocations
        .iter()
        .filter(|a| a.resource_id == "cache-1")
        .map(|a| a.quantity)
        .sum();
    assert_eq!(res.initial_quantity, res.available_quantity + allocated);
    assert_eq!(allocated, 4); // 1+1+2
    assert_eq!(res.available_quantity, 1);
}

#[test]
fn gate_h_exp002_contention_deterministic() {
    let r = SimulationEngine::run(&load("m4c_exp002_contention.toml")).unwrap();
    assert_eq!(available(&r, "cache-1"), 0);
    assert_eq!(alloc_for(&r, "agent-a", "cache-1"), 1);
    assert_eq!(alloc_for(&r, "agent-b", "cache-1"), 0);
    let allocated = r
        .resource_events
        .iter()
        .filter(|e| e.outcome == AllocationOutcome::Allocated)
        .count();
    let rejected = r
        .resource_events
        .iter()
        .filter(|e| e.outcome == AllocationOutcome::Rejected)
        .count();
    assert_eq!(allocated, 1);
    assert_eq!(rejected, 1);
    assert_eq!(r.resource_events[0].agent_id, "agent-a");
    assert_eq!(r.resource_events[0].arbitration_order, 0);
}

#[test]
fn gate_i_exp006_latency_independence() {
    let a = SimulationEngine::run(&load("m4c_exp006_latency.toml")).unwrap();
    // Flip latencies.
    let mut cfg = load("m4c_exp006_latency.toml");
    for agent in &mut cfg.agents {
        if let Some(nullwake_sim::config::AgentPolicyConfig::ExternalLlm { provider, .. }) =
            agent.policy.as_mut()
        {
            if let nullwake_sim::config::LlmProviderConfig::Mock { latency_ms, .. } = provider {
                *latency_ms = if *latency_ms == 0 { 80 } else { 0 };
            }
        }
    }
    let b = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(a.resource_events, b.resource_events);
    assert_eq!(a.final_state_hash, b.final_state_hash);
    assert_eq!(alloc_for(&a, "agent-a", "cache-1"), 1);
    assert_eq!(alloc_for(&a, "agent-b", "cache-1"), 0);
}

#[test]
fn gate_j_exp005_arbitration_sensitivity() {
    let ab = SimulationEngine::run(&load("m4c_exp005_arbitration_ab.toml")).unwrap();
    let ba_order = SimulationEngine::run(&load("m4c_exp005_arbitration_ba.toml")).unwrap();
    // TOML insertion order must not change outcomes.
    assert_eq!(ab.resource_events, ba_order.resource_events);
    assert_eq!(alloc_for(&ab, "agent-a", "cache-1"), 1);

    // True identity swap: rename agent-a <-> agent-b.
    let mut swapped = load("m4c_exp005_arbitration_ab.toml");
    for agent in &mut swapped.agents {
        agent.agent_id = if agent.agent_id == "agent-a" {
            "agent-b".into()
        } else {
            "agent-a".into()
        };
    }
    let sw = SimulationEngine::run(&swapped).unwrap();
    // Under ID arbitration, winner is still lexicographically first ID present...
    // After swap both IDs still exist; the physical agent formerly "a" is now "b".
    // Winner remains agent-a (the ID), which is the other physical body — documented limitation.
    assert_eq!(alloc_for(&sw, "agent-a", "cache-1"), 1);
    assert_eq!(alloc_for(&sw, "agent-b", "cache-1"), 0);
}

#[test]
fn gate_k_exp003_sufficient_and_event_history() {
    let r = SimulationEngine::run(&load("m4c_exp003_sufficient.toml")).unwrap();
    assert_eq!(alloc_for(&r, "agent-a", "cache-1"), 1);
    assert_eq!(alloc_for(&r, "agent-b", "cache-1"), 1);
    assert_eq!(available(&r, "cache-1"), 0);
    for e in &r.resource_events {
        assert!(!e.schema_version.is_empty());
        assert!(e.available_before >= e.available_after);
    }
}

#[test]
fn gate_l_exp007_replay_reconstructs() {
    let cfg = load("m4c_exp002_contention.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let replayed = SimulationEngine::run_with_decision_replay(&cfg, &live.decision_log).unwrap();
    assert_eq!(live.final_state_hash, replayed.final_state_hash);
    assert_eq!(live.resource_state, replayed.resource_state);
    assert_eq!(live.resource_events, replayed.resource_events);
}

#[test]
fn gate_m_exp007_authenticated_tamper_rejected() {
    let cfg = load("m4c_exp002_contention.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
    let mut tampered = live.decision_log.clone();
    if let Some(d) = tampered.iter_mut().find(|d| {
        matches!(
            d.selected_action,
            PolicyActionRequest::AcquireResource { .. }
        )
    }) {
        if let PolicyActionRequest::AcquireResource { quantity, .. } = &mut d.selected_action {
            *quantity = 99;
        }
    }
    let err = SimulationEngine::run_with_decision_replay_authenticated(&cfg, &tampered, &trusted)
        .unwrap_err();
    assert!(matches!(err, NullwakeError::DecisionReplay(_)));
}

#[test]
#[allow(clippy::len_zero)] // Explicit minimum-event check preserved from upstream gate
fn gate_n_single_and_multi_compatible() {
    assert_eq!(
        SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml"))
            .unwrap()
            .agents
            .len(),
        1
    );
    assert!(
        SimulationEngine::run(&load("m4c_exp001_single_acquire.toml"))
            .unwrap()
            .resource_events
            .len()
            >= 1
    );
}

#[test]
fn gate_o_no_unbounded_resource_loops() {
    let r = SimulationEngine::run(&load("m4c_exp002_contention.toml")).unwrap();
    use std::collections::HashMap;
    let mut counts: HashMap<(String, i64), u32> = HashMap::new();
    for d in &r.decision_log {
        *counts
            .entry((d.agent_id.clone(), d.sim_unix_seconds))
            .or_default() += 1;
    }
    assert!(counts.values().all(|&c| c <= 1));
    // Loser does not keep requesting after rejection recognition.
    let acquires = r
        .decision_log
        .iter()
        .filter(|d| {
            matches!(
                d.selected_action,
                PolicyActionRequest::AcquireResource { .. }
            )
        })
        .count();
    assert_eq!(acquires, 2); // one request each at T=0
}

#[test]
fn gate_p_no_negative_or_silent_failures() {
    let r = SimulationEngine::run(&load("m4c_exp002_contention.toml")).unwrap();
    for res in &r.resource_state.resources {
        assert!(res.available_quantity <= res.initial_quantity);
    }
    for e in &r.resource_events {
        if e.outcome == AllocationOutcome::Rejected {
            assert!(e.rejection_reason.is_some());
            assert_eq!(e.allocated_quantity, 0);
        }
        if e.outcome == AllocationOutcome::Allocated {
            assert!(e.allocated_quantity > 0);
            assert!(e.rejection_reason.is_none());
        }
    }
}
