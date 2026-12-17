//! M4A acceptance gates A–M + experiments 001–006 + simultaneous snapshot.

use nullwake_sim::agent::MovementStatus;
use nullwake_sim::config::{AgentConfig, ExperimentConfig};
use nullwake_sim::decision::{validate_decision_log_structure, DecisionLogManifest};
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::error::NullwakeError;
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
    result: &'a nullwake_sim::output::SimulationResult,
    id: &str,
) -> &'a nullwake_sim::output::AgentRunResult {
    result
        .agents
        .iter()
        .find(|a| a.agent_id == id)
        .unwrap_or_else(|| panic!("missing agent {id}"))
}

fn decisions_for<'a>(
    result: &'a nullwake_sim::output::SimulationResult,
    id: &str,
) -> Vec<&'a nullwake_sim::decision::DecisionRecord> {
    result
        .decision_log
        .iter()
        .filter(|d| d.agent_id == id)
        .collect()
}

/// Gate A: prior single-agent / env configs still green.
#[test]
fn gate_a_previous_tests_compatible() {
    let env = SimulationEngine::run(&load("synthetic_flat_env.toml")).unwrap();
    assert!(env.agents.is_empty());
    let m2 = SimulationEngine::run(&load("synthetic_agent_walk.toml")).unwrap();
    assert_eq!(
        m2.agents[0].final_state.position,
        Position2::new(60.0, 20.0)
    );
    let m3a = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    assert_eq!(
        m3a.agents[0].final_state.position,
        Position2::new(60.0, 20.0)
    );
    let m3b = SimulationEngine::run(&load("m3b_exp001_mock_nav.toml")).unwrap();
    assert_eq!(
        m3b.agents[0].final_state.position,
        Position2::new(60.0, 20.0)
    );
}

/// Gate B / Exp001: two agents independently reach goals.
#[test]
fn gate_b_exp001_independent_goals() {
    let r = SimulationEngine::run(&load("m4a_exp001_independent_nav.toml")).unwrap();
    assert_eq!(
        agent(&r, "agent-a").final_state.position,
        Position2::new(60.0, 20.0)
    );
    assert_eq!(
        agent(&r, "agent-b").final_state.position,
        Position2::new(20.0, 70.0)
    );
    assert!(decisions_for(&r, "agent-a")
        .iter()
        .any(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied));
    assert!(decisions_for(&r, "agent-b")
        .iter()
        .any(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied));
}

/// Gate C / Exp002: unrelated second agent does not alter first agent's trajectory.
#[test]
fn gate_c_exp002_isolation_control() {
    let alone = SimulationEngine::run(&load("m4a_exp002_isolation_a_alone.toml")).unwrap();
    let with_b = SimulationEngine::run(&load("m4a_exp002_isolation_a_with_b.toml")).unwrap();
    let a_alone = agent(&alone, "agent-a");
    let a_pair = agent(&with_b, "agent-a");
    assert_eq!(a_alone.final_state, a_pair.final_state);
    assert_eq!(a_alone.trajectory, a_pair.trajectory);
    let alone_dec: Vec<_> = alone
        .decision_log
        .iter()
        .map(|d| {
            (
                d.decision_index,
                d.sim_unix_seconds,
                d.selected_action.clone(),
                d.outcome.clone(),
            )
        })
        .collect();
    let pair_dec: Vec<_> = decisions_for(&with_b, "agent-a")
        .iter()
        .map(|d| {
            (
                d.decision_index,
                d.sim_unix_seconds,
                d.selected_action.clone(),
                d.outcome.clone(),
            )
        })
        .collect();
    assert_eq!(alone_dec, pair_dec);
}

/// Gate D: observations contain no other-agent private fields.
#[test]
fn gate_d_observation_isolation() {
    let r = SimulationEngine::run(&load("m4a_exp001_independent_nav.toml")).unwrap();
    for d in &r.decision_log {
        assert_eq!(d.observation.agent_id, d.agent_id);
        // Goals are the deciding agent's only; never the peer's goal coords.
        assert_eq!(d.observation.goals.len(), 1);
        if d.agent_id == "agent-a" {
            assert_eq!(d.observation.goals[0].x_m, 60.0);
            assert_eq!(d.observation.goals[0].y_m, 20.0);
        } else {
            assert_eq!(d.observation.goals[0].x_m, 20.0);
            assert_eq!(d.observation.goals[0].y_m, 70.0);
        }
        // Serialize and ensure peer agent ids never appear in observation JSON.
        let json = serde_json::to_string(&d.observation).unwrap();
        let peer = if d.agent_id == "agent-a" {
            "agent-b"
        } else {
            "agent-a"
        };
        assert!(
            !json.contains(peer),
            "observation for {} leaked peer id {}",
            d.agent_id,
            peer
        );
        if let Some(ref last) = d.observation.last_action_outcome {
            assert!(
                last.action_id.contains(&d.agent_id) || last.action_id.starts_with("policy-"),
                "last_action_outcome must belong to deciding agent"
            );
        }
    }
}

/// Gate E / Exp003: simultaneous decisions execute in ascending agent_id order.
#[test]
fn gate_e_exp003_simultaneous_deterministic_order() {
    let r = SimulationEngine::run(&load("m4a_exp003_simultaneous.toml")).unwrap();
    let at_zero: Vec<_> = r
        .decision_log
        .iter()
        .filter(|d| d.sim_unix_seconds == 0)
        .collect();
    assert_eq!(at_zero.len(), 2);
    assert_eq!(at_zero[0].agent_id, "alpha");
    assert_eq!(at_zero[1].agent_id, "zebra");
    assert!(at_zero[0].order_key < at_zero[1].order_key);
    // Stable across repeats.
    let r2 = SimulationEngine::run(&load("m4a_exp003_simultaneous.toml")).unwrap();
    assert_eq!(r.decision_log, r2.decision_log);
    assert_eq!(r.final_state_hash, r2.final_state_hash);
}

/// Gate F / Exp004: different wall-clock latencies do not alter outcomes.
#[test]
fn gate_f_exp004_latency_invariant() {
    let baseline = SimulationEngine::run(&load("m4a_exp004_latency_baseline.toml")).unwrap();
    let skewed = SimulationEngine::run(&load("m4a_exp004_latency_skewed.toml")).unwrap();
    assert_eq!(baseline.final_state_hash, skewed.final_state_hash);
    assert_eq!(
        agent(&baseline, "agent-a").trajectory,
        agent(&skewed, "agent-a").trajectory
    );
    assert_eq!(
        agent(&baseline, "agent-b").trajectory,
        agent(&skewed, "agent-b").trajectory
    );
    // Decision actions/order match; inference latency provenance may differ.
    let strip = |r: &nullwake_sim::output::SimulationResult| {
        r.decision_log
            .iter()
            .map(|d| {
                (
                    d.order_key,
                    d.agent_id.clone(),
                    d.decision_index,
                    d.sim_unix_seconds,
                    d.selected_action.clone(),
                    d.outcome.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(strip(&baseline), strip(&skewed));
    for d in &skewed.decision_log {
        if let Some(inf) = &d.inference {
            assert!(!inf.request_id.is_empty());
            assert_eq!(
                d.observation.agent_id, d.agent_id,
                "request binding must keep agent identity"
            );
        }
    }
}

/// Gate G: multi-agent replay reproduces identical physical states.
#[test]
fn gate_g_multi_agent_replay() {
    let cfg = load("m4a_exp001_independent_nav.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let replayed = SimulationEngine::run_with_decision_replay(&cfg, &live.decision_log).unwrap();
    assert_eq!(live.final_state_hash, replayed.final_state_hash);
    assert_eq!(
        agent(&live, "agent-a").trajectory,
        agent(&replayed, "agent-a").trajectory
    );
    assert_eq!(
        agent(&live, "agent-b").trajectory,
        agent(&replayed, "agent-b").trajectory
    );
    assert_eq!(
        agent(&live, "agent-a").final_state,
        agent(&replayed, "agent-a").final_state
    );
    assert_eq!(
        agent(&live, "agent-b").final_state,
        agent(&replayed, "agent-b").final_state
    );
}

/// Gate H / Exp005: authenticated replay rejects cross-agent tampering.
#[test]
fn gate_h_exp005_cross_agent_tamper_rejected() {
    let cfg = load("m4a_exp001_independent_nav.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();

    // Swap agent identities on a pair of simultaneous-ish decisions.
    let mut tampered = live.decision_log.clone();
    let a_idx = tampered
        .iter()
        .position(|d| d.agent_id == "agent-a")
        .unwrap();
    let b_idx = tampered
        .iter()
        .position(|d| d.agent_id == "agent-b")
        .unwrap();
    tampered[a_idx].agent_id = "agent-b".into();
    tampered[a_idx].observation.agent_id = "agent-b".into();
    tampered[b_idx].agent_id = "agent-a".into();
    tampered[b_idx].observation.agent_id = "agent-a".into();
    // Recompute digests after observation mutation.
    for d in &mut tampered {
        d.observation_digest = nullwake_sim::hashutil::hash_json(&d.observation).unwrap();
    }

    let err = SimulationEngine::run_with_decision_replay_authenticated(&cfg, &tampered, &trusted)
        .unwrap_err();
    match err {
        NullwakeError::DecisionReplay(msg) => {
            assert!(
                msg.contains("digest")
                    || msg.contains("agent")
                    || msg.contains("order")
                    || msg.contains("contiguous")
                    || msg.contains("reordered")
                    || msg.contains("duplicate"),
                "unexpected rejection: {msg}"
            );
        }
        other => panic!("expected DecisionReplay, got {other:?}"),
    }

    // Payload rewrite on one agent's action.
    let mut payload = live.decision_log.clone();
    if let Some(d) = payload.iter_mut().find(|d| {
        d.agent_id == "agent-a" && matches!(d.selected_action, PolicyActionRequest::WalkTo { .. })
    }) {
        d.selected_action = PolicyActionRequest::WalkTo { x_m: 1.0, y_m: 1.0 };
    }
    let err2 = SimulationEngine::run_with_decision_replay_authenticated(&cfg, &payload, &trusted)
        .unwrap_err();
    assert!(matches!(err2, NullwakeError::DecisionReplay(_)));
}

/// Gate I: duplicate agent identities rejected at config validate.
#[test]
fn gate_i_duplicate_agent_ids_rejected() {
    let mut cfg = load("m4a_exp001_independent_nav.toml");
    cfg.agents[1].agent_id = "agent-a".into();
    let err = cfg.validate().unwrap_err();
    match err {
        NullwakeError::Validation(msg) => {
            assert!(msg.contains("duplicate") || msg.contains("agent"))
        }
        other => panic!("expected Validation, got {other:?}"),
    }
}

/// Gate J / Exp006: isolate_agent failure policy; peer continues.
#[test]
fn gate_j_exp006_policy_failure_isolation() {
    let r = SimulationEngine::run(&load("m4a_exp006_policy_failure.toml")).unwrap();
    assert_eq!(
        agent(&r, "agent-a").final_state.position,
        Position2::new(60.0, 20.0)
    );
    // Failed agent stays at start (never walks).
    assert_eq!(
        agent(&r, "agent-b").final_state.position,
        Position2::new(80.0, 80.0)
    );
    assert!(decisions_for(&r, "agent-b")
        .iter()
        .any(|d| d.outcome == DecisionOutcomeKind::PolicyFailed));
    assert!(decisions_for(&r, "agent-a")
        .iter()
        .any(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied));

    // Default abort_experiment still aborts the whole run.
    let mut abort_cfg = load("m4a_exp006_policy_failure.toml");
    abort_cfg.on_agent_policy_failure = "abort_experiment".into();
    abort_cfg.experiment_id = "m4a-exp006-abort".into();
    let err = SimulationEngine::run(&abort_cfg).unwrap_err();
    assert!(matches!(err, NullwakeError::PolicyFailure(_)));
}

/// Gate K: existing single-agent configs remain compatible.
#[test]
fn gate_k_single_agent_compatible() {
    let r = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    assert_eq!(r.agents.len(), 1);
    assert_eq!(r.agents[0].final_state.position, Position2::new(60.0, 20.0));
    // Per-agent decision_index still contiguous from 0.
    for (i, d) in r.decision_log.iter().enumerate() {
        assert_eq!(d.decision_index, i as u64);
        assert_eq!(d.order_key, i as u64);
    }
}

/// Gate L: multi-agent remains headless (no GUI deps; pure SimulationEngine).
#[test]
fn gate_l_headless() {
    let r = SimulationEngine::run(&load("m4a_exp001_independent_nav.toml")).unwrap();
    assert!(!r.final_state_hash.is_empty());
    assert_eq!(r.agents.len(), 2);
}

/// Gate M: no implicit communication — peer goals never appear in observations;
/// agents never reference each other in rationales or action ids beyond self.
#[test]
fn gate_m_no_implicit_communication() {
    let r = SimulationEngine::run(&load("m4a_exp001_independent_nav.toml")).unwrap();
    for d in &r.decision_log {
        assert!(!d.rationale.to_lowercase().contains("agent-a") || d.agent_id == "agent-a");
        assert!(!d.rationale.to_lowercase().contains("agent-b") || d.agent_id == "agent-b");
        for g in &d.observation.goals {
            if d.agent_id == "agent-a" {
                assert_ne!((g.x_m, g.y_m), (20.0, 70.0));
            } else {
                assert_ne!((g.x_m, g.y_m), (60.0, 20.0));
            }
        }
    }
}

#[test]
fn structural_log_rejects_reordered_simultaneous() {
    let cfg = load("m4a_exp003_simultaneous.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let mut bad = live.decision_log.clone();
    // Find first simultaneous pair and reverse agent order while keeping timestamps.
    if let Some(i) = bad.windows(2).position(|w| {
        w[0].sim_unix_seconds == w[1].sim_unix_seconds && w[0].agent_id < w[1].agent_id
    }) {
        bad.swap(i, i + 1);
        // Keep order_keys increasing so only agent-order check fires... swap order_keys too
        // so structure sees reordered agent_ids at same t.
        let err = validate_decision_log_structure(&bad).unwrap_err();
        match err {
            NullwakeError::DecisionReplay(msg) => {
                assert!(
                    msg.contains("reordered")
                        || msg.contains("non-increasing")
                        || msg.contains("contiguous")
                        || msg.contains("duplicate"),
                    "{msg}"
                );
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn max_nine_agents_ok_ten_rejected() {
    let mut cfg = load("m4a_exp001_independent_nav.toml");
    // Expand to 9 goal-seekers in corners of domain.
    cfg.agents.clear();
    for i in 0..9 {
        let x = 5.0 + (i % 3) as f64 * 30.0;
        let y = 5.0 + (i / 3) as f64 * 30.0;
        cfg.agents.push(AgentConfig {
            agent_id: format!("hiker-{i}"),
            initial_x_m: x,
            initial_y_m: y,
            initial_orientation_deg: 0.0,
            walk_speed_m_s: 1.0,
            script: vec![],
            policy: None,
            sensing: Default::default(),
        });
    }
    cfg.validate().unwrap();
    cfg.agents.push(AgentConfig {
        agent_id: "hiker-9".into(),
        initial_x_m: 1.0,
        initial_y_m: 1.0,
        initial_orientation_deg: 0.0,
        walk_speed_m_s: 1.0,
        script: vec![],
        policy: None,
        sensing: Default::default(),
    });
    assert!(cfg.validate().is_err());
}

/// Simultaneous decisions share one pre-decision world snapshot (ambient + pre-apply kinematics).
#[test]
fn simultaneous_observations_share_pre_decision_world() {
    let r = SimulationEngine::run(&load("m4a_exp001_independent_nav.toml")).unwrap();
    let at_zero: Vec<_> = r
        .decision_log
        .iter()
        .filter(|d| d.sim_unix_seconds == 0)
        .collect();
    assert_eq!(at_zero.len(), 2);
    assert_eq!(
        at_zero[0].observation.ambient_temperature_c,
        at_zero[1].observation.ambient_temperature_c
    );
    assert_eq!(
        at_zero[0].observation.wind_speed_m_s,
        at_zero[1].observation.wind_speed_m_s
    );
    // Started stationary; WalkTo proposals must not have mutated observed status before record.
    for d in &at_zero {
        assert_eq!(d.observation.movement_status, MovementStatus::Stationary);
        assert!(matches!(
            d.selected_action,
            PolicyActionRequest::WalkTo { .. }
        ));
        assert_eq!(
            d.observation.self_position,
            if d.agent_id == "agent-a" {
                Position2::new(10.0, 10.0)
            } else {
                Position2::new(80.0, 80.0)
            }
        );
    }
    // After apply, agents are walking (or already progressed) — observations stayed pre-apply.
    assert_ne!(
        agent(&r, "agent-a").final_state.position,
        Position2::new(10.0, 10.0)
    );
}

/// Reversing agent-id order does not change the physical information available at T.
#[test]
fn reversing_agent_ids_preserves_information_at_t() {
    let r = SimulationEngine::run(&load("m4a_exp003_simultaneous.toml")).unwrap();
    // Physical roles: alpha at (80,80), zebra at (10,10).
    let at_zero: Vec<_> = r
        .decision_log
        .iter()
        .filter(|d| d.sim_unix_seconds == 0)
        .collect();
    let by_pos = |x: f64, y: f64| {
        at_zero
            .iter()
            .find(|d| {
                (d.observation.self_position.x_m - x).abs() < 1e-9
                    && (d.observation.self_position.y_m - y).abs() < 1e-9
            })
            .unwrap()
    };
    let at_10 = by_pos(10.0, 10.0);
    let at_80 = by_pos(80.0, 80.0);
    assert_eq!(at_10.agent_id, "zebra");
    assert_eq!(at_80.agent_id, "alpha");
    // Same ambient regardless of decide order (alpha before zebra by id).
    assert_eq!(
        at_10.observation.ambient_temperature_c,
        at_80.observation.ambient_temperature_c
    );
    assert_eq!(
        at_10.observation.movement_status,
        MovementStatus::Stationary
    );
    assert_eq!(
        at_80.observation.movement_status,
        MovementStatus::Stationary
    );

    // Compare against Exp001 naming (agent-a first lexicographically, same starts as zebra/alpha swapped roles).
    let r2 = SimulationEngine::run(&load("m4a_exp001_independent_nav.toml")).unwrap();
    let a0 = r2
        .decision_log
        .iter()
        .find(|d| d.agent_id == "agent-a" && d.sim_unix_seconds == 0)
        .unwrap();
    // agent-a start (10,10) matches zebra's observed kinematics/ambient at T.
    assert_eq!(
        a0.observation.self_position,
        at_10.observation.self_position
    );
    assert_eq!(
        a0.observation.ambient_temperature_c,
        at_10.observation.ambient_temperature_c
    );
    assert_eq!(
        a0.observation.movement_status,
        at_10.observation.movement_status
    );
}

/// Latency must not change recorded observations (sim time frozen during inference).
#[test]
fn latency_does_not_change_simultaneous_observations() {
    let baseline = SimulationEngine::run(&load("m4a_exp004_latency_baseline.toml")).unwrap();
    let skewed = SimulationEngine::run(&load("m4a_exp004_latency_skewed.toml")).unwrap();
    let strip_obs = |r: &nullwake_sim::output::SimulationResult| {
        r.decision_log
            .iter()
            .map(|d| {
                (
                    d.order_key,
                    d.agent_id.clone(),
                    d.observation_digest.clone(),
                    d.observation.self_position,
                    d.observation.movement_status,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(strip_obs(&baseline), strip_obs(&skewed));
}

/// Completion-triggered decisions occur after prior-action apply, before same-T proposal apply.
#[test]
fn completion_triggered_follows_event_order() {
    let r = SimulationEngine::run(&load("m4a_exp001_independent_nav.toml")).unwrap();
    // First decisions at t=0 from configured schedule (not completion).
    let first_a = r
        .decision_log
        .iter()
        .find(|d| d.agent_id == "agent-a")
        .unwrap();
    assert_eq!(first_a.sim_unix_seconds, 0);
    assert!(first_a.observation.last_action_outcome.is_none());
    // Later GoalSatisfied follows a Completed walk (physical then observation).
    let satisfied = r
        .decision_log
        .iter()
        .find(|d| d.agent_id == "agent-a" && d.outcome == DecisionOutcomeKind::GoalSatisfied)
        .unwrap();
    let last = satisfied.observation.last_action_outcome.as_ref().unwrap();
    assert!(last.completed);
    assert!(last.physical_event_unix_seconds <= satisfied.sim_unix_seconds);
}

/// Replay preserves snapshot observations and order_key contract.
#[test]
fn replay_preserves_snapshot_and_order() {
    let cfg = load("m4a_exp001_independent_nav.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let replayed = SimulationEngine::run_with_decision_replay(&cfg, &live.decision_log).unwrap();
    assert_eq!(live.final_state_hash, replayed.final_state_hash);
    assert_eq!(
        live.decision_log
            .iter()
            .map(|d| (
                d.order_key,
                d.agent_id.clone(),
                d.observation_digest.clone()
            ))
            .collect::<Vec<_>>(),
        replayed
            .decision_log
            .iter()
            .map(|d| (
                d.order_key,
                d.agent_id.clone(),
                d.observation_digest.clone()
            ))
            .collect::<Vec<_>>()
    );
    let manifest = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
    SimulationEngine::run_with_decision_replay_authenticated(&cfg, &live.decision_log, &manifest)
        .unwrap();
}
