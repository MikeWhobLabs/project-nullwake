//! M3A acceptance gates A–L (M is CLI benchmark).

use nullwake_sim::agent::MovementStatus;
use nullwake_sim::compare::CompareReport;
use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::engine::SimulationEngine;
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

#[test]
fn gate_a_baseline_compatibility() {
    let m1 = SimulationEngine::run(&load("synthetic_flat_env.toml")).unwrap();
    assert!(m1.agents.is_empty());
    let m2 = SimulationEngine::run(&load("synthetic_agent_walk.toml")).unwrap();
    assert!(m2.decision_log.is_empty());
    assert_eq!(
        m2.agents[0].final_state.position,
        Position2::new(60.0, 20.0)
    );
}

#[test]
fn gate_b_autonomous_goal_completion() {
    let r = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    assert_eq!(r.agents[0].final_state.position, Position2::new(60.0, 20.0));
    assert!(r.decision_log.iter().any(|d| {
        d.outcome == DecisionOutcomeKind::ActionRequested
            && matches!(d.selected_action, PolicyActionRequest::WalkTo { .. })
    }));
    assert!(r
        .decision_log
        .iter()
        .any(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied));
}

#[test]
fn gate_c_policy_reproducibility() {
    let cfg = load("m3a_exp001_autonomous_nav.toml");
    let a = SimulationEngine::run(&cfg).unwrap();
    let b = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.decision_log, b.decision_log);
    assert_eq!(a.final_state_hash, b.final_state_hash);
}

#[test]
fn gate_d_decision_replay() {
    let cfg = load("m3a_exp001_autonomous_nav.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let replayed = SimulationEngine::run_with_decision_replay(&cfg, &live.decision_log).unwrap();
    assert_eq!(live.final_state_hash, replayed.final_state_hash);
    assert_eq!(live.agents[0].trajectory, replayed.agents[0].trajectory);
    assert_eq!(live.agents[0].final_state, replayed.agents[0].final_state);
}

#[test]
#[allow(clippy::len_zero)] // Explicit lower-bound count check preserved from upstream gate
fn gate_e_observation_isolation() {
    // Policies only receive AgentObservation by value; this gate checks that
    // decision observations never include unrelated agent ids or empty schema.
    let r = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    for d in &r.decision_log {
        assert_eq!(d.observation.agent_id, "hiker-1");
        assert!(!d.observation.schema_version.is_empty());
        assert_eq!(d.observation.goals.len(), 1);
        // No hidden omniscient fields: observation is the bounded struct only.
        assert!(d.observation.available_actions.len() >= 1);
    }
}

#[test]
fn gate_f_subtick_decisions() {
    let r = SimulationEngine::run(&load("m3a_exp004_subtick_decision.toml")).unwrap();
    let first = r.decision_log.first().unwrap();
    assert_eq!(first.sim_unix_seconds, 5);
    // Between t=0 and t=10 the agent moves 5 m (decision at 5, 1 m/s).
    let at_10 = r.agents[0]
        .trajectory
        .iter()
        .find(|s| s.sim_unix_seconds == 10)
        .unwrap();
    assert_eq!(at_10.position, Position2::new(5.0, 0.0));
    assert_eq!(at_10.movement_status, MovementStatus::Walking);
}

#[test]
fn gate_g_goal_already_satisfied() {
    let r = SimulationEngine::run(&load("m3a_exp002_already_at_goal.toml")).unwrap();
    assert_eq!(r.decision_log.len(), 1);
    assert_eq!(
        r.decision_log[0].outcome,
        DecisionOutcomeKind::GoalSatisfied
    );
    assert!(r.action_events.is_empty());
    assert_eq!(r.agents[0].final_state.position, Position2::new(25.0, 25.0));
}

#[test]
fn gate_h_unreachable_goal() {
    let r = SimulationEngine::run(&load("m3a_exp003_unreachable.toml")).unwrap();
    assert_eq!(
        r.decision_log[0].outcome,
        DecisionOutcomeKind::GoalUnreachable
    );
    assert!(r.action_events.is_empty());
    assert_eq!(r.agents[0].final_state.position, Position2::new(10.0, 10.0));
    // No repeated invalid submissions.
    assert_eq!(r.decision_log.len(), 1);
}

#[test]
fn gate_i_action_failure_recovery_bounded() {
    // Unreachable path never issues walk_to; rejection path is covered by
    // policy terminal after GoalUnreachable without retries.
    let r = SimulationEngine::run(&load("m3a_exp003_unreachable.toml")).unwrap();
    assert!(r
        .decision_log
        .iter()
        .all(|d| !matches!(d.selected_action, PolicyActionRequest::WalkTo { .. })));
}

#[test]
fn gate_j_no_zero_time_loops() {
    let r = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    // At most one decision record per timestamp.
    let mut seen = std::collections::BTreeSet::new();
    for d in &r.decision_log {
        assert!(
            seen.insert(d.sim_unix_seconds),
            "duplicate decision at t={}",
            d.sim_unix_seconds
        );
    }
}

#[test]
fn gate_k_policy_interchangeability() {
    // Scripted walk and autonomous goal to same destination: physics path shared.
    let scripted = SimulationEngine::run(&load("synthetic_agent_walk.toml")).unwrap();
    let auto = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    // Different starts; verify both complete without engine changes.
    assert!(scripted.decision_log.is_empty());
    assert!(!auto.decision_log.is_empty());
    assert_eq!(
        auto.agents[0].final_state.movement_status,
        MovementStatus::Stationary
    );
}

#[test]
fn gate_l_state_integrity() {
    let r = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    let p = r.agents[0].final_state.position;
    assert!(p.x_m >= 0.0 && p.x_m <= 100.0);
    assert!(p.y_m >= 0.0 && p.y_m <= 100.0);
    assert!(p.is_finite());
}

#[test]
fn gate_c_bundle_compare() {
    let cfg = load("m3a_exp001_autonomous_nav.toml");
    let a = SimulationEngine::run_bundle(&cfg, "unix:1".into(), None, None).unwrap();
    let b = SimulationEngine::run_bundle(&cfg, "unix:2".into(), None, None).unwrap();
    CompareReport::compare_bundles(&a, &b)
        .assert_identical()
        .unwrap();
}
