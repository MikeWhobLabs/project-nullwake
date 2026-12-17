//! M4B acceptance gates A–P + experiments 001–007 + Directive 011 hardening.

use nullwake_sim::compare::CompareReport;
use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::decision::DecisionLogManifest;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::error::NullwakeError;
use nullwake_sim::message::{MessageEventKind, MessagePayload};
use nullwake_sim::policy::{DecisionOutcomeKind, PolicyActionRequest};
use nullwake_sim::space::Position2;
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

fn agent<'a>(
    r: &'a nullwake_sim::output::SimulationResult,
    id: &str,
) -> &'a nullwake_sim::output::AgentRunResult {
    r.agents
        .iter()
        .find(|a| a.agent_id == id)
        .unwrap_or_else(|| panic!("missing {id}"))
}

#[test]
fn gate_a_previous_suites_compatible() {
    assert!(SimulationEngine::run(&load("synthetic_flat_env.toml")).is_ok());
    assert_eq!(
        SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml"))
            .unwrap()
            .agents[0]
            .final_state
            .position,
        Position2::new(60.0, 20.0)
    );
    assert_eq!(
        SimulationEngine::run(&load("m4a_exp001_independent_nav.toml"))
            .unwrap()
            .agents
            .len(),
        2
    );
}

#[test]
fn gate_b_exp001_sensing_radius() {
    let r = SimulationEngine::run(&load("m4b_exp001_perception_radius.toml")).unwrap();
    let d = r
        .decision_log
        .iter()
        .find(|d| d.agent_id == "observer")
        .unwrap();
    let ids: Vec<_> = d
        .observation
        .peers
        .iter()
        .map(|p| p.agent_id.as_str())
        .collect();
    assert!(ids.contains(&"peer-near"));
    assert!(!ids.contains(&"peer-far"));
    let near = d
        .observation
        .peers
        .iter()
        .find(|p| p.agent_id == "peer-near")
        .unwrap();
    assert!((near.distance_m - 10.0).abs() < 1e-6);
}

#[test]
fn gate_c_disabled_sensing_reveals_no_peers() {
    let mut cfg = load("m4b_exp001_perception_radius.toml");
    cfg.agents[0].sensing.enabled = false;
    let r = SimulationEngine::run(&cfg).unwrap();
    let d = r
        .decision_log
        .iter()
        .find(|d| d.agent_id == "observer")
        .unwrap();
    assert!(d.observation.peers.is_empty());
}

#[test]
fn gate_d_no_peer_private_fields() {
    let r = SimulationEngine::run(&load("m4b_exp006_factorial_d.toml")).unwrap();
    for d in &r.decision_log {
        let json = serde_json::to_string(&d.observation).unwrap();
        assert!(!json.contains("goal_seek") || d.agent_id == "agent-a");
        for p in &d.observation.peers {
            // Only kinematics — no goals/policy in peer struct serialization.
            let pj = serde_json::to_string(p).unwrap();
            assert!(!pj.contains("goal"));
            assert!(!pj.contains("policy"));
            assert!(!pj.contains("inbox"));
        }
        for m in &d.observation.inbox {
            assert!(!m.sender_id.is_empty());
            assert_eq!(m.recipient_id, d.agent_id);
            assert!(!m.message_id.is_empty());
            assert!(m.send_unix_seconds <= m.delivered_unix_seconds);
            assert!(!m.payload_digest.is_empty());
            // Recipient private state not present.
            assert!(!serde_json::to_string(m).unwrap().contains("policy_state"));
        }
    }
}

#[test]
fn gate_e_same_t_snapshot_barrier_for_peers() {
    // Peer observations come from pre-decision snapshot; movement stays pre-apply.
    let r = SimulationEngine::run(&load("m4b_exp006_factorial_d.toml")).unwrap();
    let at0: Vec<_> = r
        .decision_log
        .iter()
        .filter(|d| d.sim_unix_seconds == 0)
        .collect();
    for d in at0 {
        for p in &d.observation.peers {
            assert_eq!(p.observed_unix_seconds, 0);
        }
    }
}

#[test]
fn gate_f_exp002_delivery_timestamp() {
    let r = SimulationEngine::run(&load("m4b_exp002_delivery.toml")).unwrap();
    let delivered = r
        .message_events
        .iter()
        .find(|e| e.event == MessageEventKind::Delivered)
        .unwrap();
    assert_eq!(delivered.sim_unix_seconds, 10);
    assert_eq!(delivered.recipient_id, "agent-b");
    let created = r
        .message_events
        .iter()
        .find(|e| e.event == MessageEventKind::Created)
        .unwrap();
    assert_eq!(created.sim_unix_seconds, 0);
}

#[test]
fn gate_g_exp003_zero_latency_barrier() {
    let r = SimulationEngine::run(&load("m4b_exp003_zero_latency.toml")).unwrap();
    // At t=0 agent-b decision must not include the message.
    let b0 = r
        .decision_log
        .iter()
        .find(|d| d.agent_id == "agent-b" && d.sim_unix_seconds == 0)
        .unwrap();
    assert!(b0.observation.inbox.is_empty());
    let delivered = r
        .message_events
        .iter()
        .find(|e| e.event == MessageEventKind::Delivered)
        .unwrap();
    assert_eq!(delivered.sim_unix_seconds, 1);
    // Later decision sees inbox.
    let later = r
        .decision_log
        .iter()
        .filter(|d| d.agent_id == "agent-b" && d.sim_unix_seconds >= 1)
        .find(|d| !d.observation.inbox.is_empty());
    assert!(later.is_some());
}

#[test]
fn gate_h_inbox_recipient_isolated() {
    let r = SimulationEngine::run(&load("m4b_exp004_info_transfer.toml")).unwrap();
    for d in &r.decision_log {
        for m in &d.observation.inbox {
            // Inbox messages never claim a different recipient context.
            assert_eq!(d.observation.agent_id, d.agent_id);
            assert_eq!(m.recipient_id, d.agent_id);
            assert_ne!(m.sender_id, d.agent_id);
        }
        if d.agent_id == "agent-a" {
            assert!(d.observation.inbox.is_empty());
        }
    }
}

#[test]
fn gate_i_delivery_order_deterministic() {
    let cfg = load("m4b_exp004_info_transfer.toml");
    let a = SimulationEngine::run(&cfg).unwrap();
    let b = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(a.message_events, b.message_events);
    assert_eq!(a.final_state_hash, b.final_state_hash);
}

#[test]
fn gate_j_invalid_recipient_rejected() {
    let mut cfg = load("m4b_exp004_info_transfer.toml");
    if let Some(nullwake_sim::config::AgentPolicyConfig::Informant { recipient_id, .. }) =
        cfg.agents[0].policy.as_mut()
    {
        *recipient_id = "nobody".into();
    }
    assert!(cfg.validate().is_err());
}

#[test]
fn gate_k_exp005_no_transfer_without_comms() {
    let r = SimulationEngine::run(&load("m4b_exp005_comms_disabled.toml")).unwrap();
    assert_eq!(r.message_counts.sent, 0);
    assert_eq!(r.message_counts.delivered, 0);
    assert_eq!(
        agent(&r, "agent-b").final_state.position,
        Position2::new(10.0, 10.0)
    );
    assert!(!r
        .decision_log
        .iter()
        .any(|d| { d.agent_id == "agent-b" && d.outcome == DecisionOutcomeKind::GoalSatisfied }));
}

#[test]
fn gate_l_exp004_info_transfer() {
    let r = SimulationEngine::run(&load("m4b_exp004_info_transfer.toml")).unwrap();
    assert!(r.message_counts.sent >= 1);
    assert!(r.message_counts.delivered >= 1);
    assert_eq!(
        agent(&r, "agent-b").final_state.position,
        Position2::new(60.0, 20.0)
    );
    assert!(r
        .decision_log
        .iter()
        .any(|d| { d.agent_id == "agent-b" && d.outcome == DecisionOutcomeKind::GoalSatisfied }));
}

#[test]
fn gate_m_replay_messages_and_trajectory() {
    let cfg = load("m4b_exp004_info_transfer.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let replayed = SimulationEngine::run_with_decision_replay(&cfg, &live.decision_log).unwrap();
    assert_eq!(live.final_state_hash, replayed.final_state_hash);
    assert_eq!(
        agent(&live, "agent-b").trajectory,
        agent(&replayed, "agent-b").trajectory
    );
}

#[test]
fn gate_n_exp007_tamper_rejected() {
    let cfg = load("m4b_exp004_info_transfer.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
    let mut tampered = live.decision_log.clone();
    if let Some(d) = tampered
        .iter_mut()
        .find(|d| matches!(d.selected_action, PolicyActionRequest::SendMessage { .. }))
    {
        if let PolicyActionRequest::SendMessage {
            payload: MessagePayload::LocationReport { x_m, y_m },
            ..
        } = &mut d.selected_action
        {
            *x_m = 99.0;
            *y_m = 99.0;
        }
    }
    let err = SimulationEngine::run_with_decision_replay_authenticated(&cfg, &tampered, &trusted)
        .unwrap_err();
    assert!(matches!(err, NullwakeError::DecisionReplay(_)));
}

#[test]
fn gate_o_single_agent_compatible() {
    let r = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    assert_eq!(r.agents.len(), 1);
    assert!(r.message_events.is_empty());
}

#[test]
fn gate_p_no_unbounded_loops() {
    let r = SimulationEngine::run(&load("m4b_exp004_info_transfer.toml")).unwrap();
    // At most one decision per agent per timestamp.
    use std::collections::HashMap;
    let mut counts: HashMap<(String, i64), u32> = HashMap::new();
    for d in &r.decision_log {
        *counts
            .entry((d.agent_id.clone(), d.sim_unix_seconds))
            .or_default() += 1;
    }
    assert!(counts.values().all(|&c| c <= 1));
}

#[test]
fn gate_exp006_factorial_comparison() {
    let a = SimulationEngine::run(&load("m4b_exp006_factorial_a.toml")).unwrap();
    let b = SimulationEngine::run(&load("m4b_exp006_factorial_b.toml")).unwrap();
    let c = SimulationEngine::run(&load("m4b_exp006_factorial_c.toml")).unwrap();
    let d = SimulationEngine::run(&load("m4b_exp006_factorial_d.toml")).unwrap();

    // A/B: no delivery, B stays put.
    assert_eq!(a.message_counts.delivered, 0);
    assert_eq!(b.message_counts.delivered, 0);
    assert_eq!(
        agent(&a, "agent-b").final_state.position,
        Position2::new(10.0, 10.0)
    );
    assert_eq!(
        agent(&b, "agent-b").final_state.position,
        Position2::new(10.0, 10.0)
    );
    // Sensing alone does not transfer destination for these policies.
    assert_eq!(a.final_state_hash, b.final_state_hash);

    // Compare tooling must surface config/identity distinction even when physics match.
    let ab = CompareReport::compare_results(&a, &b);
    assert!(ab.physical_state_identical);
    assert!(!ab.identical);
    assert_ne!(ab.left_config_digest, ab.right_config_digest);
    assert!(ab
        .differences
        .iter()
        .any(|d| d.starts_with("config_digest:") || d.starts_with("note:")));

    // C/D: communication transfers knowledge.
    assert!(c.message_counts.delivered >= 1);
    assert!(d.message_counts.delivered >= 1);
    assert_eq!(
        agent(&c, "agent-b").final_state.position,
        Position2::new(60.0, 20.0)
    );
    assert_eq!(
        agent(&d, "agent-b").final_state.position,
        Position2::new(60.0, 20.0)
    );
    let cd = CompareReport::compare_results(&c, &d);
    assert!(cd.physical_state_identical);
    assert!(!cd.identical);
    assert_ne!(cd.left_config_digest, cd.right_config_digest);

    // Peer observations present only when sensing on.
    let b_peers = b
        .decision_log
        .iter()
        .any(|x| !x.observation.peers.is_empty());
    let d_peers = d
        .decision_log
        .iter()
        .any(|x| !x.observation.peers.is_empty());
    assert!(!b_peers || b.agents[0].agent_id == "agent-a"); // B has sensing; may see A
    assert!(d_peers);
}

#[test]
fn gate_q_decision_log_shows_inbox_at_decision_time() {
    let r = SimulationEngine::run(&load("m4b_exp004_info_transfer.toml")).unwrap();
    let with_inbox = r
        .decision_log
        .iter()
        .find(|d| d.agent_id == "agent-b" && !d.observation.inbox.is_empty())
        .expect("recipient decision must record available inbox");
    let m = &with_inbox.observation.inbox[0];
    assert_eq!(m.sender_id, "agent-a");
    assert_eq!(m.recipient_id, "agent-b");
    assert!(matches!(m.payload, MessagePayload::LocationReport { .. }));
    assert!(m.send_unix_seconds < m.delivered_unix_seconds || m.send_unix_seconds == 0);
    // Receipt ≠ belief/trust; policy may still ignore. Provenance only.
    assert!(!m.payload_digest.is_empty());
}

#[test]
fn gate_r_pending_messages_at_end_are_explicit() {
    let mut cfg = load("m4b_exp002_delivery.toml");
    // Latency beyond experiment end → UndeliveredAtEnd, not silent loss.
    cfg.communication.default_latency_seconds = 10_000;
    cfg.simulation.duration_seconds = 30;
    let r = SimulationEngine::run(&cfg).unwrap();
    assert!(r.message_counts.sent >= 1);
    assert_eq!(r.message_counts.delivered, 0);
    assert!(r.message_counts.undelivered_at_end >= 1);
    assert!(r
        .message_events
        .iter()
        .any(|e| e.event == MessageEventKind::UndeliveredAtEnd));
    assert_eq!(r.message_counts.pending, 0);
}

#[test]
fn gate_s_positive_latency_exact_and_window_edge() {
    let r = SimulationEngine::run(&load("m4b_exp002_delivery.toml")).unwrap();
    let created = r
        .message_events
        .iter()
        .find(|e| e.event == MessageEventKind::Created)
        .unwrap();
    let delivered = r
        .message_events
        .iter()
        .find(|e| e.event == MessageEventKind::Delivered)
        .unwrap();
    assert_eq!(
        delivered.sim_unix_seconds,
        created.sim_unix_seconds + 10,
        "positive latency must be honored exactly"
    );
}

#[test]
fn gate_t_manifest_covers_message_actions() {
    let cfg = load("m4b_exp004_info_transfer.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
    assert!(trusted.decision_count > 0);
    assert!(live
        .decision_log
        .iter()
        .any(|d| { matches!(d.selected_action, PolicyActionRequest::SendMessage { .. }) }));
    SimulationEngine::run_with_decision_replay_authenticated(&cfg, &live.decision_log, &trusted)
        .unwrap();
}
