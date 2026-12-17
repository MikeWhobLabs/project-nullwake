//! M2 acceptance gates A–K (L is CLI benchmark).

use nullwake_sim::action::{ActionEventKind, ActionKind, ActionRejectReason};
use nullwake_sim::agent::MovementStatus;
use nullwake_sim::compare::CompareReport;
use nullwake_sim::config::{AgentConfig, ExperimentConfig, ScriptedActionConfig};
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::output::RunBundle;
use nullwake_sim::space::Position2;
use std::path::PathBuf;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("configs/examples")
}

fn load_example(name: &str) -> ExperimentConfig {
    let path = examples_dir().join(name);
    ExperimentConfig::load_toml(&path).unwrap_or_else(|e| {
        panic!("failed to load {}: {e}", path.display());
    })
}

/// Gate A: single-agent reproducibility.
#[test]
fn gate_a_single_agent_reproducibility() {
    let cfg = load_example("synthetic_agent_walk.toml");
    let a = SimulationEngine::run(&cfg).unwrap();
    let b = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(a, b);
    let ba = SimulationEngine::run_bundle(&cfg, "unix:1".into(), Some("a".into()), None).unwrap();
    let bb = SimulationEngine::run_bundle(&cfg, "unix:9".into(), Some("b".into()), None).unwrap();
    CompareReport::compare_bundles(&ba, &bb)
        .assert_identical()
        .unwrap();
}

/// Gate B: movement distance and timing.
#[test]
fn gate_b_movement_correctness() {
    let cfg = load_example("synthetic_agent_walk.toml");
    let result = SimulationEngine::run(&cfg).unwrap();
    let agent = &result.agents[0];
    assert_eq!(agent.final_state.position, Position2::new(60.0, 20.0));
    assert_eq!(
        agent.final_state.movement_status,
        MovementStatus::Stationary
    );
    // 50 m at 1 m/s with 10 s steps → arrive at t=50.
    let at_50 = agent
        .trajectory
        .iter()
        .find(|s| s.sim_unix_seconds == 50)
        .unwrap();
    assert_eq!(at_50.position, Position2::new(60.0, 20.0));
    assert_eq!(at_50.movement_status, MovementStatus::Stationary);
    assert!(result
        .action_events
        .iter()
        .any(|e| e.event == ActionEventKind::Completed && e.action_id == "walk-east"));
}

/// Gate C: boundary enforcement.
#[test]
fn gate_c_boundary_enforcement() {
    let mut cfg = load_example("synthetic_agent_walk.toml");
    cfg.agents[0].script = vec![ScriptedActionConfig {
        action_id: "oob".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: 10_000.0,
            y_m: 20.0,
        },
    }];
    let result = SimulationEngine::run(&cfg).unwrap();
    let start = Position2::new(10.0, 20.0);
    assert_eq!(result.agents[0].final_state.position, start);
    let rejected = result
        .action_events
        .iter()
        .find(|e| e.event == ActionEventKind::Rejected)
        .unwrap();
    assert_eq!(
        rejected.reason,
        Some(ActionRejectReason::OutOfBoundsDestination)
    );
}

/// Gate D: action sequencing at the same timestamp.
#[test]
fn gate_d_action_sequencing() {
    let mut cfg = load_example("synthetic_agent_walk.toml");
    // walk then stop at t=0 → ends stationary at start (stop wins by order).
    cfg.agents[0].script = vec![
        ScriptedActionConfig {
            action_id: "walk-a".into(),
            at_unix_seconds: 0,
            kind: ActionKind::WalkTo {
                x_m: 60.0,
                y_m: 20.0,
            },
        },
        ScriptedActionConfig {
            action_id: "stop-a".into(),
            at_unix_seconds: 0,
            kind: ActionKind::Stop,
        },
    ];
    let result = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(
        result.agents[0].final_state.position,
        Position2::new(10.0, 20.0)
    );
    assert_eq!(
        result.agents[0].final_state.movement_status,
        MovementStatus::Stationary
    );
    let types: Vec<_> = result
        .action_events
        .iter()
        .map(|e| (e.action_id.as_str(), e.event.clone()))
        .collect();
    assert!(types
        .iter()
        .any(|(id, e)| *id == "walk-a" && *e == ActionEventKind::Started));
    assert!(types
        .iter()
        .any(|(id, e)| *id == "walk-a" && *e == ActionEventKind::Interrupted));
    assert!(types
        .iter()
        .any(|(id, e)| *id == "stop-a" && *e == ActionEventKind::Completed));
}

/// Gate E: stop interrupts movement.
#[test]
fn gate_e_interruption() {
    let cfg = load_example("synthetic_agent_walk_stop.toml");
    let result = SimulationEngine::run(&cfg).unwrap();
    // 1 m/s for 30 s → 30 m east from x=10 → x=40.
    assert_eq!(
        result.agents[0].final_state.position,
        Position2::new(40.0, 20.0)
    );
    assert_eq!(
        result.agents[0].final_state.movement_status,
        MovementStatus::Stationary
    );
    assert!(result
        .action_events
        .iter()
        .any(|e| { e.action_id == "walk-east" && e.event == ActionEventKind::Interrupted }));
    assert!(result
        .action_events
        .iter()
        .any(|e| e.action_id == "stop-early" && e.event == ActionEventKind::Completed));
}

/// Gate F: unfinished movement at end.
#[test]
fn gate_f_partial_completion() {
    let mut cfg = load_example("synthetic_agent_walk.toml");
    // 70 m at 1 m/s needs 70 s; duration 50 s → incomplete.
    cfg.simulation.duration_seconds = 50;
    cfg.agents[0].script[0] = ScriptedActionConfig {
        action_id: "long-walk".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: 80.0,
            y_m: 20.0,
        },
    };
    let result = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(
        result.agents[0].final_state.position,
        Position2::new(60.0, 20.0)
    );
    assert_eq!(
        result.agents[0].final_state.movement_status,
        MovementStatus::Walking
    );
    assert!(result
        .action_events
        .iter()
        .any(|e| { e.action_id == "long-walk" && e.event == ActionEventKind::IncompleteAtEnd }));
}

/// Gate G: invalid actions rejected without corrupting state.
#[test]
fn gate_g_invalid_actions() {
    let mut cfg = load_example("synthetic_agent_stationary.toml");
    let start = Position2::new(10.0, 10.0);
    cfg.agents[0].script = vec![ScriptedActionConfig {
        action_id: "bad".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: -1.0,
            y_m: 10.0,
        },
    }];
    let result = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(result.agents[0].final_state.position, start);
    assert_eq!(
        result.agents[0].final_state.movement_status,
        MovementStatus::Stationary
    );
    assert_eq!(
        result.action_events[0].reason,
        Some(ActionRejectReason::OutOfBoundsDestination)
    );
}

/// Gate H: M1 environment-only configs still work.
#[test]
fn gate_h_backward_compatibility() {
    let cfg = load_example("synthetic_flat_env.toml");
    let result = SimulationEngine::run(&cfg).unwrap();
    assert!(result.agents.is_empty());
    assert!(result.scripted_actions.is_empty());
    assert_eq!(result.ticks_completed, 60);
    let uneven = load_example("synthetic_uneven_duration.toml");
    let u = SimulationEngine::run(&uneven).unwrap();
    assert_eq!(u.ticks_completed, 2);
    assert_eq!(u.remainder_seconds, 5);
}

/// Gate I: replay and state hashing.
#[test]
fn gate_i_replay_and_hashing() {
    let cfg = load_example("synthetic_agent_walk_stop.toml");
    let a = SimulationEngine::run_bundle(&cfg, "unix:0".into(), None, None).unwrap();
    let b = SimulationEngine::run_bundle(&cfg, "unix:1".into(), None, None).unwrap();
    assert_eq!(a.result.final_state_hash, b.result.final_state_hash);
    assert_eq!(a.result.agents[0].trajectory, b.result.agents[0].trajectory);
    assert_eq!(
        a.result.agents[0].final_state,
        b.result.agents[0].final_state
    );
    CompareReport::compare_bundles(&a, &b)
        .assert_identical()
        .unwrap();

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("result.json");
    a.write_json(&path).unwrap();
    let loaded = RunBundle::read_json(&path).unwrap();
    assert_eq!(loaded.result.final_state_hash, a.result.final_state_hash);
    assert_eq!(loaded.result.agents, a.result.agents);
}

/// Gate J: headless / no external services (structural).
#[test]
fn gate_j_headless_operation() {
    let cfg = load_example("synthetic_agent_walk.toml");
    let result = SimulationEngine::run(&cfg).unwrap();
    assert!(!result.agents.is_empty());
    assert!(!result.seed.stochastic_models_active);
}

/// Gate K: movement invariants.
#[test]
fn gate_k_movement_invariants() {
    // Zero-distance
    let mut cfg = load_example("synthetic_agent_walk.toml");
    cfg.agents[0].script = vec![ScriptedActionConfig {
        action_id: "zero".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: 10.0,
            y_m: 20.0,
        },
    }];
    let zero = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(
        zero.agents[0].final_state.position,
        Position2::new(10.0, 20.0)
    );
    assert!(zero.action_events.iter().any(|e| {
        e.event == ActionEventKind::Completed
            && e.detail.as_deref() == Some("zero-distance walk_to")
    }));

    // Exact tick-boundary completion (50 m / 1 m/s / 10 s step).
    let walk = SimulationEngine::run(&load_example("synthetic_agent_walk.toml")).unwrap();
    let completed_at = walk
        .action_events
        .iter()
        .find(|e| e.event == ActionEventKind::Completed && e.action_id == "walk-east")
        .unwrap();
    assert_eq!(completed_at.sim_unix_seconds, 50);

    // Non-divisible movement duration: 25 m at 1 m/s with 10 s steps → 3 ticks (30 s),
    // last tick only 5 m needed but full step budget allows completion mid-model as
    // distance-capped (completes within the third step at t=30).
    let mut nd = load_example("synthetic_agent_walk.toml");
    nd.agents[0].script = vec![ScriptedActionConfig {
        action_id: "short".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: 35.0,
            y_m: 20.0,
        },
    }];
    let ndr = SimulationEngine::run(&nd).unwrap();
    assert_eq!(
        ndr.agents[0].final_state.position,
        Position2::new(35.0, 20.0)
    );
    let done = ndr
        .action_events
        .iter()
        .find(|e| e.action_id == "short" && e.event == ActionEventKind::Completed)
        .unwrap();
    assert_eq!(done.sim_unix_seconds, 30);

    // Edge-of-map destination
    let mut edge = load_example("synthetic_agent_walk.toml");
    edge.agents[0].initial_x_m = 90.0;
    edge.agents[0].initial_y_m = 90.0;
    edge.agents[0].script = vec![ScriptedActionConfig {
        action_id: "edge".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: 100.0,
            y_m: 100.0,
        },
    }];
    let er = SimulationEngine::run(&edge).unwrap();
    assert_eq!(
        er.agents[0].final_state.position,
        Position2::new(100.0, 100.0)
    );
}

#[test]
fn stationary_example_stays_put() {
    let cfg = load_example("synthetic_agent_stationary.toml");
    let result = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(
        result.agents[0].final_state.position,
        Position2::new(10.0, 10.0)
    );
    assert!(matches!(
        result.agents[0].final_state.movement_status,
        MovementStatus::Waiting | MovementStatus::Stationary
    ));
}

#[test]
fn rejects_initial_out_of_bounds_agent() {
    let mut cfg = load_example("synthetic_agent_walk.toml");
    cfg.agents[0].initial_x_m = -1.0;
    assert!(cfg.validate().is_err());
}

#[test]
fn m4_rejects_more_than_nine_agents() {
    let mut cfg = load_example("synthetic_agent_walk.toml");
    for i in 2..=10 {
        cfg.agents.push(AgentConfig {
            agent_id: format!("hiker-{i}"),
            initial_x_m: 5.0,
            initial_y_m: 5.0,
            initial_orientation_deg: 0.0,
            walk_speed_m_s: 1.0,
            script: vec![],
            policy: None,
            sensing: Default::default(),
        });
    }
    assert!(cfg.validate().is_err());
}

#[test]
fn m4_allows_two_scripted_agents() {
    let mut cfg = load_example("synthetic_agent_walk.toml");
    cfg.agents.push(AgentConfig {
        agent_id: "hiker-2".into(),
        initial_x_m: 5.0,
        initial_y_m: 5.0,
        initial_orientation_deg: 0.0,
        walk_speed_m_s: 1.0,
        script: vec![],
        policy: None,
        sensing: Default::default(),
    });
    cfg.validate().unwrap();
}
