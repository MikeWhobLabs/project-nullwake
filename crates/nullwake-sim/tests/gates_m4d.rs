//! M4D acceptance gates A–R + integrated causal experiments 001–010.

use nullwake_sim::causal::{CausalCompareReport, ConditionMetrics};
use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::decision::DecisionLogManifest;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::error::NullwakeError;
use nullwake_sim::policy::PolicyActionRequest;
use nullwake_sim::resource::AllocationOutcome;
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

fn known_map(cfg: &ExperimentConfig) -> Vec<(String, bool)> {
    cfg.agents
        .iter()
        .map(|a| {
            let known = matches!(
                &a.policy,
                Some(nullwake_sim::config::AgentPolicyConfig::CacheExpedition {
                    known_x_m: Some(_),
                    known_y_m: Some(_),
                    ..
                })
            );
            (a.agent_id.clone(), known)
        })
        .collect()
}

fn alloc(r: &nullwake_sim::SimulationResult, agent: &str) -> u64 {
    r.resource_state
        .allocations
        .iter()
        .filter(|a| a.agent_id == agent)
        .map(|a| a.quantity)
        .sum()
}

fn run_cell(
    name: &str,
) -> (
    ExperimentConfig,
    nullwake_sim::SimulationResult,
    ConditionMetrics,
) {
    let cfg = load(name);
    let r = SimulationEngine::run(&cfg).unwrap();
    let comms = cfg.communication.enabled;
    let supply = cfg.resources[0].initial_quantity;
    let id = cfg.experiment_id.clone();
    let m = CausalCompareReport::metrics_for(id, comms, supply, &r, &known_map(&cfg));
    (cfg, r, m)
}

#[test]
fn gate_a_m0_m4c_compatible() {
    assert!(SimulationEngine::run(&load("synthetic_flat_env.toml")).is_ok());
    assert!(SimulationEngine::run(&load("m4c_exp002_contention.toml")).is_ok());
    assert!(SimulationEngine::run(&load("m4d_factor_a.toml")).is_ok());
}

#[test]
fn gate_b_policy_uses_only_observation_fields() {
    // Structural: every CacheExpedition decision observation is a value snapshot
    // (no world handle). B with sensing off and no inbox never sees resources.
    let (_c, r, _) = run_cell("m4d_factor_a.toml");
    for d in &r.decision_log {
        assert!(!d.observation.schema_version.is_empty());
        assert_eq!(d.policy_id, "cache_expedition");
        if d.agent_id == "agent-b" {
            assert!(d.observation.resources.is_empty());
            assert!(d.observation.inbox.is_empty());
        }
    }
}

#[test]
fn gate_c_same_policy_all_cells() {
    for name in [
        "m4d_factor_a.toml",
        "m4d_factor_b.toml",
        "m4d_factor_c.toml",
        "m4d_factor_d.toml",
    ] {
        let cfg = load(name);
        for a in &cfg.agents {
            match &a.policy {
                Some(nullwake_sim::config::AgentPolicyConfig::CacheExpedition {
                    policy_id,
                    policy_version,
                    ..
                }) => {
                    assert_eq!(policy_id, "cache_expedition");
                    assert_eq!(policy_version, "1.0.0");
                }
                other => panic!("{name}: expected cache_expedition, got {other:?}"),
            }
        }
    }
}

#[test]
fn gate_d_exp001_comms_off_no_leak() {
    let (_c, r, m) = run_cell("m4d_factor_a.toml");
    let b = m.agents.iter().find(|a| a.agent_id == "agent-b").unwrap();
    assert!(!b.information_received);
    assert_eq!(b.successful_allocations, 0);
    assert_eq!(alloc(&r, "agent-b"), 0);
    // B never walks toward cache via privileged knowledge: no walk_to to (60,20).
    let b_walks: Vec<_> = r
        .decision_log
        .iter()
        .filter(|d| d.agent_id == "agent-b")
        .filter_map(|d| match &d.selected_action {
            PolicyActionRequest::WalkTo { x_m, y_m } => Some((*x_m, *y_m)),
            _ => None,
        })
        .collect();
    assert!(
        b_walks
            .iter()
            .all(|(x, y)| (*x - 60.0).abs() > 1e-6 || (*y - 20.0).abs() > 1e-6),
        "B must not walk to cache without information: {b_walks:?}"
    );
    assert_eq!(r.message_counts.delivered, 0);
}

#[test]
fn gate_e_exp002_comms_on_transfer_and_conservation() {
    let (_c, r, m) = run_cell("m4d_factor_b.toml");
    let b = m.agents.iter().find(|a| a.agent_id == "agent-b").unwrap();
    assert!(b.information_received);
    assert!(r.message_counts.delivered >= 1);
    let total: u64 = r
        .resource_state
        .allocations
        .iter()
        .map(|a| a.quantity)
        .sum();
    assert!(total <= 1);
    let avail = r.resource_state.resources[0].available_quantity;
    assert_eq!(
        r.resource_state.resources[0].initial_quantity,
        avail + total
    );
}

#[test]
fn gate_f_exp003_comms_off_supply2_b_uninformed() {
    let (_c, r, m) = run_cell("m4d_factor_c.toml");
    let b = m.agents.iter().find(|a| a.agent_id == "agent-b").unwrap();
    assert!(!b.information_received);
    assert_eq!(alloc(&r, "agent-b"), 0);
    assert_eq!(alloc(&r, "agent-a"), 1);
}

#[test]
fn gate_g_exp004_comms_on_supply2_both_can_acquire() {
    let (_c, r, m) = run_cell("m4d_factor_d.toml");
    let b = m.agents.iter().find(|a| a.agent_id == "agent-b").unwrap();
    assert!(b.information_received);
    assert_eq!(alloc(&r, "agent-a"), 1);
    assert_eq!(alloc(&r, "agent-b"), 1);
    assert_eq!(r.resource_state.resources[0].available_quantity, 0);
}

#[test]
fn gate_h_exp006_contention_arbitration() {
    // Simultaneous near-cache starts with supply 1.
    let mut cfg = load("m4d_factor_b.toml");
    cfg.resources[0].initial_quantity = 1;
    cfg.communication.enabled = false; // both informed via known coords
    for a in &mut cfg.agents {
        if let Some(nullwake_sim::config::AgentPolicyConfig::CacheExpedition {
            known_x_m,
            known_y_m,
            share_with,
            ..
        }) = a.policy.as_mut()
        {
            *known_x_m = Some(60.0);
            *known_y_m = Some(20.0);
            *share_with = None;
        }
        a.initial_x_m = 60.0;
        a.initial_y_m = 20.0;
    }
    let r = SimulationEngine::run(&cfg).unwrap();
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
    assert_eq!(alloc(&r, "agent-a"), 1);
}

#[test]
fn gate_i_same_t_snapshot_no_leak() {
    let mut cfg = load("m4d_factor_d.toml");
    for a in &mut cfg.agents {
        a.initial_x_m = 60.0;
        a.initial_y_m = 20.0;
        if let Some(nullwake_sim::config::AgentPolicyConfig::CacheExpedition {
            known_x_m,
            known_y_m,
            share_with,
            ..
        }) = a.policy.as_mut()
        {
            *known_x_m = Some(60.0);
            *known_y_m = Some(20.0);
            *share_with = None;
        }
    }
    cfg.resources[0].initial_quantity = 1;
    cfg.communication.enabled = false;
    let r = SimulationEngine::run(&cfg).unwrap();
    let at0: Vec<_> = r
        .decision_log
        .iter()
        .filter(|d| d.sim_unix_seconds == 0)
        .collect();
    for d in at0 {
        if let Some(res) = d.observation.resources.first() {
            assert_eq!(res.available_quantity, 1);
        }
    }
}

#[test]
fn gate_j_bounded_phases_no_loops() {
    let (_c, r, _) = run_cell("m4d_factor_d.toml");
    use std::collections::HashMap;
    let mut counts: HashMap<(String, i64), u32> = HashMap::new();
    for d in &r.decision_log {
        *counts
            .entry((d.agent_id.clone(), d.sim_unix_seconds))
            .or_default() += 1;
        assert!(d.rationale.contains("phase=") || d.rationale.contains("replay"));
    }
    assert!(counts.values().all(|&c| c <= 1));
}

#[test]
fn gate_k_exp007_replay() {
    let (cfg, live, _) = run_cell("m4d_factor_d.toml");
    let replayed = SimulationEngine::run_with_decision_replay(&cfg, &live.decision_log).unwrap();
    assert_eq!(live.final_state_hash, replayed.final_state_hash);
    assert_eq!(live.resource_events, replayed.resource_events);
    assert_eq!(live.message_events, replayed.message_events);
}

#[test]
fn gate_l_exp007_tamper() {
    let (cfg, live, _) = run_cell("m4d_factor_b.toml");
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
    let mut tampered = live.decision_log.clone();
    if let Some(d) = tampered.iter_mut().find(|d| {
        matches!(
            d.selected_action,
            PolicyActionRequest::SendMessage { .. } | PolicyActionRequest::AcquireResource { .. }
        )
    }) {
        match &mut d.selected_action {
            PolicyActionRequest::AcquireResource { quantity, .. } => *quantity = 99,
            PolicyActionRequest::SendMessage { payload, .. } => {
                if let nullwake_sim::message::MessagePayload::LocationReport { x_m, .. } = payload {
                    *x_m = 0.0;
                }
            }
            _ => {}
        }
    }
    let err = SimulationEngine::run_with_decision_replay_authenticated(&cfg, &tampered, &trusted)
        .unwrap_err();
    assert!(matches!(err, NullwakeError::DecisionReplay(_)));
}

#[test]
fn gate_m_n_factorial_contrasts() {
    let (_, _, a) = run_cell("m4d_factor_a.toml");
    let (_, _, b) = run_cell("m4d_factor_b.toml");
    let (_, _, c) = run_cell("m4d_factor_c.toml");
    let (_, _, d) = run_cell("m4d_factor_d.toml");
    let report = CausalCompareReport::from_factorial(a, b, c, d);
    assert_eq!(report.changed_variables.len(), 2);
    assert!(!report.held_constant.is_empty());
    let b_alloc = report
        .contrasts
        .iter()
        .find(|c| c.metric == "agent_b_allocated")
        .unwrap();
    // Comms on should increase B's allocation at supply 2 (0→1).
    assert!(b_alloc.delta_comms_at_supply_2 >= 1.0);
    // Comms off: B stays 0 at both supplies.
    assert_eq!(b_alloc.delta_supply_at_comms_off, 0.0);
}

#[test]
fn gate_o_compat_and_headless() {
    assert_eq!(
        SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml"))
            .unwrap()
            .agents
            .len(),
        1
    );
}

#[test]
fn gate_p_conservation_all_cells() {
    for name in [
        "m4d_factor_a.toml",
        "m4d_factor_b.toml",
        "m4d_factor_c.toml",
        "m4d_factor_d.toml",
        "m4d_exp005_latency.toml",
    ] {
        let r = SimulationEngine::run(&load(name)).unwrap();
        for res in &r.resource_state.resources {
            let allocated: u64 = r
                .resource_state
                .allocations
                .iter()
                .filter(|a| a.resource_id == res.resource_id)
                .map(|a| a.quantity)
                .sum();
            assert_eq!(res.initial_quantity, res.available_quantity + allocated);
        }
    }
}

#[test]
fn gate_exp005_latency_deterministic_difference() {
    let (_c0, r0, _) = run_cell("m4d_factor_d.toml"); // latency 0, supply 2
    let (_c1, r1, _) = run_cell("m4d_exp005_latency.toml");
    let t0 = r0
        .decision_log
        .iter()
        .find(|d| {
            d.agent_id == "agent-b"
                && d.observation.inbox.iter().any(|m| {
                    matches!(
                        m.payload,
                        nullwake_sim::message::MessagePayload::LocationReport { .. }
                    )
                })
        })
        .map(|d| d.sim_unix_seconds);
    let t1 = r1
        .decision_log
        .iter()
        .find(|d| {
            d.agent_id == "agent-b"
                && d.observation.inbox.iter().any(|m| {
                    matches!(
                        m.payload,
                        nullwake_sim::message::MessagePayload::LocationReport { .. }
                    )
                })
        })
        .map(|d| d.sim_unix_seconds);
    assert!(t0.is_some() && t1.is_some());
    assert!(t1.unwrap() >= t0.unwrap());
    // Both still allocate under supply=2.
    assert_eq!(alloc(&r1, "agent-a") + alloc(&r1, "agent-b"), 2);
}

#[test]
fn gate_exp008_isolation_regression() {
    let (_c, r, m) = run_cell("m4d_factor_a.toml");
    for d in r.decision_log.iter().filter(|d| d.agent_id == "agent-b") {
        assert!(d.observation.resources.is_empty());
        assert!(d.observation.inbox.is_empty());
    }
    assert!(
        !m.agents
            .iter()
            .find(|a| a.agent_id == "agent-b")
            .unwrap()
            .information_received
    );
}

#[test]
fn gate_exp009_message_triggers_decision() {
    let (_c, r, _) = run_cell("m4d_factor_b.toml");
    // Delivery schedules recipient decision at delivery time (existing rule).
    let delivered = r
        .message_events
        .iter()
        .find(|e| e.event == nullwake_sim::message::MessageEventKind::Delivered)
        .unwrap();
    assert!(r.decision_log.iter().any(|d| {
        d.agent_id == delivered.recipient_id && d.sim_unix_seconds == delivered.sim_unix_seconds
    }));
}

#[test]
fn gate_exp010_factorial_report_machine_readable() {
    let (_, _, a) = run_cell("m4d_factor_a.toml");
    let (_, _, b) = run_cell("m4d_factor_b.toml");
    let (_, _, c) = run_cell("m4d_factor_c.toml");
    let (_, _, d) = run_cell("m4d_factor_d.toml");
    let report = CausalCompareReport::from_factorial(a, b, c, d);
    let json = serde_json::to_string_pretty(&report).unwrap();
    assert!(json.contains("interaction"));
    assert!(json.contains("supported_conclusions"));
    assert!(!report.interpretation.is_empty());
    // Control 4: A still acquires when comms disabled.
    assert_eq!(
        report.conditions[0]
            .agents
            .iter()
            .find(|a| a.agent_id == "agent-a")
            .unwrap()
            .successful_allocations,
        1
    );
}

#[test]
fn gate_q_no_human_realism_claims_in_assumptions() {
    let cfg = load("m4d_factor_d.toml");
    assert!(cfg
        .assumptions
        .iter()
        .any(|a| a.to_lowercase().contains("not a human")));
}

#[test]
fn gate_r_all_experiments_headless() {
    for name in [
        "m4d_factor_a.toml",
        "m4d_factor_b.toml",
        "m4d_factor_c.toml",
        "m4d_factor_d.toml",
        "m4d_exp005_latency.toml",
    ] {
        let r = SimulationEngine::run(&load(name)).unwrap();
        assert!(!r.final_state_hash.is_empty(), "{name}");
        assert!(!r.agents.is_empty(), "{name}");
    }
}
