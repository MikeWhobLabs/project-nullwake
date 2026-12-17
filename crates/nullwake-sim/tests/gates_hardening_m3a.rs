//! M3A hardening: recognition timeline, replay integrity, observation isolation,
//! and simultaneous scheduling edge cases.

use nullwake_sim::action::{ActionEventKind, ActionKind};
use nullwake_sim::agent::MovementStatus;
use nullwake_sim::config::{
    AgentConfig, AgentPolicyConfig, EngineRef, EnvironmentParams, ExperimentConfig,
    ExperimentMetadata, ScriptedActionConfig, SimulationParams, CONFIG_SCHEMA_VERSION, ENGINE_NAME,
};
use nullwake_sim::decision::{
    validate_decision_log_against_config, validate_decision_log_structure, DecisionLogManifest,
};
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::error::NullwakeError;
use nullwake_sim::hashutil::hash_json;
use nullwake_sim::policy::{DecisionOutcomeKind, PolicyActionRequest};
use nullwake_sim::provenance::Provenance;
use nullwake_sim::space::Position2;
use nullwake_sim::terrain::{TerrainConfig, TerrainKind, TERRAIN_SCHEMA_VERSION};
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

fn base_cfg(duration: i64, step: i64) -> ExperimentConfig {
    ExperimentConfig {
        schema_version: CONFIG_SCHEMA_VERSION.to_string(),
        experiment_id: "m3a-hardening".into(),
        assumptions: vec![],
        engine: EngineRef {
            name: ENGINE_NAME.into(),
            api_version: CONFIG_SCHEMA_VERSION.into(),
        },
        simulation: SimulationParams::new(0, duration, step, 1),
        environment: EnvironmentParams {
            weather: None,
            ambient_temperature_c: -10.0,
            wind_speed_m_s: 0.0,
            wind_direction_deg: 0.0,
            provenance: Provenance::synthetic("m3a-hardening"),
        },
        terrain: TerrainConfig {
            schema_version: TERRAIN_SCHEMA_VERSION.to_string(),
            kind: TerrainKind::Flat {
                width_cells: 40,
                height_cells: 40,
                cell_size_m: 5.0,
                elevation_m: 0.0,
            },
            provenance: Provenance::synthetic("m3a-hardening"),
            coordinate_reference: None,
        },
        agents: vec![AgentConfig {
            agent_id: "hiker-1".into(),
            initial_x_m: 0.0,
            initial_y_m: 0.0,
            initial_orientation_deg: 90.0,
            walk_speed_m_s: 1.0,
            script: vec![],
            policy: None,
            sensing: Default::default(),
        }],
        on_agent_policy_failure: "abort_experiment".into(),
        communication: nullwake_sim::config::CommunicationConfig::default(),
        resources: vec![],
        thermal_objects: vec![],
        metadata: ExperimentMetadata::default(),
    }
}

fn goal_seek(
    goal_x: f64,
    goal_y: f64,
    first: i64,
    on_completion: bool,
    extras: Vec<i64>,
) -> AgentPolicyConfig {
    AgentPolicyConfig::GoalSeek {
        policy_id: "goal_seek".into(),
        policy_version: "1.0.0".into(),
        goal_x_m: goal_x,
        goal_y_m: goal_y,
        goal_tolerance_m: 0.0,
        first_decision_unix_seconds: first,
        schedule_decision_on_completion: on_completion,
        extra_decision_unix_seconds: extras,
    }
}

fn assert_replay_err(err: NullwakeError, needle: &str) {
    let msg = err.to_string();
    assert!(
        msg.contains(needle),
        "expected error containing '{needle}', got: {msg}"
    );
}

// ---------------------------------------------------------------------------
// 1. Physical arrival vs policy recognition
// ---------------------------------------------------------------------------

#[test]
fn recognition_goal_reached_between_decision_timestamps() {
    // Walk completes during ticks; recognition deferred to t=80.
    let mut cfg = base_cfg(100, 10);
    cfg.experiment_id = "recog-between".into();
    cfg.agents[0].initial_x_m = 0.0;
    cfg.agents[0].initial_y_m = 0.0;
    cfg.agents[0].policy = Some(goal_seek(50.0, 0.0, 0, false, vec![80]));

    let r = SimulationEngine::run(&cfg).unwrap();
    let satisfied = r
        .decision_log
        .iter()
        .find(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied)
        .expect("GoalSatisfied");
    assert_eq!(satisfied.sim_unix_seconds, 80);
    let phys = satisfied.physical_event_unix_seconds.expect("physical");
    let obs = satisfied
        .policy_observation_unix_seconds
        .expect("observation");
    assert!(
        phys < 80,
        "physical completion should precede deferred recognition"
    );
    assert_eq!(obs, 80);
    assert_eq!(satisfied.sim_unix_seconds, obs);
    assert_eq!(r.agents[0].final_state.position, Position2::new(50.0, 0.0));
}

#[test]
fn recognition_goal_reached_exactly_at_decision_timestamp() {
    let cfg = load("m3a_exp001_autonomous_nav.toml");
    let r = SimulationEngine::run(&cfg).unwrap();
    let satisfied = r
        .decision_log
        .iter()
        .find(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied)
        .unwrap();
    let phys = satisfied.physical_event_unix_seconds.unwrap();
    let obs = satisfied.policy_observation_unix_seconds.unwrap();
    assert_eq!(phys, obs);
    assert_eq!(obs, satisfied.sim_unix_seconds);
}

#[test]
fn recognition_goal_reached_before_next_scheduled_decision() {
    // Same deferred pattern: physical arrives before the next scheduled decide.
    let mut cfg = base_cfg(120, 10);
    cfg.experiment_id = "recog-before-next".into();
    cfg.agents[0].policy = Some(goal_seek(40.0, 0.0, 0, false, vec![100]));
    let r = SimulationEngine::run(&cfg).unwrap();

    let completed = r
        .action_events
        .iter()
        .find(|e| e.action_id.starts_with("policy-") && e.event == ActionEventKind::Completed)
        .unwrap();
    let satisfied = r
        .decision_log
        .iter()
        .find(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied)
        .unwrap();
    assert!(completed.sim_unix_seconds < satisfied.sim_unix_seconds);
    assert_eq!(
        satisfied.physical_event_unix_seconds,
        Some(completed.sim_unix_seconds)
    );
    assert_eq!(
        satisfied.policy_observation_unix_seconds,
        Some(satisfied.sim_unix_seconds)
    );
}

#[test]
fn recognition_goal_already_satisfied_at_start() {
    let r = SimulationEngine::run(&load("m3a_exp002_already_at_goal.toml")).unwrap();
    assert_eq!(r.decision_log.len(), 1);
    let d = &r.decision_log[0];
    assert_eq!(d.outcome, DecisionOutcomeKind::GoalSatisfied);
    assert_eq!(d.sim_unix_seconds, 0);
    assert!(d.physical_event_unix_seconds.is_none());
    assert!(d.policy_observation_unix_seconds.is_none());
    assert!(r.action_events.is_empty());
}

// ---------------------------------------------------------------------------
// 2. Decision replay integrity (negative tests)
// ---------------------------------------------------------------------------

fn live_exp001() -> (ExperimentConfig, nullwake_sim::SimulationResult) {
    let cfg = load("m3a_exp001_autonomous_nav.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    (cfg, live)
}

#[test]
fn replay_rejects_missing_decision_index_gap() {
    let (cfg, live) = live_exp001();
    let mut log = live.decision_log.clone();
    assert!(log.len() >= 2);
    // Drop the first record; remaining entry still claims decision_index=1.
    log.remove(0);
    let err = validate_decision_log_against_config(&log, &cfg).unwrap_err();
    assert_replay_err(err, "decision_index");
}

#[test]
fn replay_rejects_duplicate_decision_index() {
    let (cfg, live) = live_exp001();
    let mut log = live.decision_log.clone();
    let dup = log[0].clone();
    log.insert(1, dup);
    let err = validate_decision_log_against_config(&log, &cfg).unwrap_err();
    assert_replay_err(err, "duplicate decision_index");
}

#[test]
fn replay_rejects_out_of_order_timestamps() {
    let (cfg, live) = live_exp001();
    let mut log = live.decision_log.clone();
    if log.len() >= 2 {
        let t0 = log[0].sim_unix_seconds;
        log[1].sim_unix_seconds = t0 - 1;
        log[1].decision_index = 1;
        let err = validate_decision_log_against_config(&log, &cfg).unwrap_err();
        assert_replay_err(err, "out-of-order");
    }
}

#[test]
fn replay_rejects_altered_action_via_authenticated_manifest() {
    let (cfg, live) = live_exp001();
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
    let mut tampered = live.decision_log.clone();
    if let PolicyActionRequest::WalkTo { x_m, .. } = &mut tampered[0].selected_action {
        *x_m += 1.0;
    } else {
        panic!("expected WalkTo");
    }
    // Self-consistent: rehash observation digest unused for action field — structure still OK.
    validate_decision_log_structure(&tampered).unwrap();
    // But not authenticated original evidence.
    let err = SimulationEngine::run_with_decision_replay_authenticated(&cfg, &tampered, &trusted)
        .unwrap_err();
    assert_replay_err(err, "digest mismatch");
}

#[test]
fn replay_rejects_invalid_decision_timestamp() {
    let (cfg, live) = live_exp001();
    let mut log = live.decision_log.clone();
    log[0].sim_unix_seconds = -99;
    let err = validate_decision_log_against_config(&log, &cfg).unwrap_err();
    assert_replay_err(err, "invalid decision timestamp");
}

#[test]
fn replay_rejects_incompatible_configuration_digest() {
    let (cfg, live) = live_exp001();
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
    let mut other = cfg.clone();
    other.simulation.seed = 999;
    other.experiment_id = "tampered-config".into();
    let err = SimulationEngine::run_with_decision_replay_authenticated(
        &other,
        &live.decision_log,
        &trusted,
    )
    .unwrap_err();
    assert_replay_err(err, "incompatible configuration");
}

#[test]
fn replay_rejects_policy_id_mismatch() {
    let (cfg, live) = live_exp001();
    let mut log = live.decision_log.clone();
    for d in &mut log {
        d.policy_id = "not_goal_seek".into();
    }
    let err = validate_decision_log_against_config(&log, &cfg).unwrap_err();
    assert_replay_err(err, "policy_id mismatch");
}

#[test]
fn replay_rejects_policy_version_mismatch() {
    let (cfg, live) = live_exp001();
    let mut log = live.decision_log.clone();
    for d in &mut log {
        d.policy_version = "9.9.9".into();
    }
    let err = validate_decision_log_against_config(&log, &cfg).unwrap_err();
    assert_replay_err(err, "policy_version mismatch");
}

#[test]
fn replay_rejects_corrupted_observation_digest() {
    let (cfg, live) = live_exp001();
    let mut log = live.decision_log.clone();
    log[0].observation_digest = "0".repeat(64);
    let err = validate_decision_log_against_config(&log, &cfg).unwrap_err();
    assert_replay_err(err, "corrupted observation_digest");
}

#[test]
fn self_consistent_modified_log_is_not_authenticated_evidence() {
    let (cfg, live) = live_exp001();
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();

    // Truncate terminal GoalSatisfied, reindex — internally valid, different digest.
    let mut modified = live.decision_log.clone();
    modified.pop();
    for (i, d) in modified.iter_mut().enumerate() {
        d.decision_index = i as u64;
        d.order_key = i as u64;
    }
    validate_decision_log_against_config(&modified, &cfg).unwrap();
    let err =
        nullwake_sim::decision::verify_decision_log_manifest(&modified, &trusted).unwrap_err();
    assert_replay_err(err, "digest mismatch");

    // Unauthenticated replay of truncated log may still execute.
    let _ = SimulationEngine::run_with_decision_replay(&cfg, &modified).unwrap();
}

#[test]
fn authenticated_replay_matches_live() {
    let (cfg, live) = live_exp001();
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
    let replayed = SimulationEngine::run_with_decision_replay_authenticated(
        &cfg,
        &live.decision_log,
        &trusted,
    )
    .unwrap();
    assert_eq!(live.final_state_hash, replayed.final_state_hash);
}

// ---------------------------------------------------------------------------
// 3. Observation integrity
// ---------------------------------------------------------------------------

#[test]
fn observation_contains_only_permitted_fields() {
    let r = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    for d in &r.decision_log {
        let obs = &d.observation;
        // Permitted: self kinematics, ambient, configured goals, available actions,
        // last terminal outcome summary. No other agents, no terrain grid, no RNG.
        assert_eq!(obs.agent_id, "hiker-1");
        assert!(obs.goals.iter().all(|g| g.goal_id == "primary"));
        let json = serde_json::to_value(obs).unwrap();
        let obj = json.as_object().unwrap();
        let permitted = [
            "schema_version",
            "sim_unix_seconds",
            "agent_id",
            "self_position",
            "self_orientation_deg",
            "movement_status",
            "position_knowledge",
            "ambient_temperature_c",
            "wind_speed_m_s",
            "wind_direction_deg",
            "goals",
            "available_actions",
            "last_action_outcome",
        ];
        for key in obj.keys() {
            assert!(
                permitted.contains(&key.as_str()),
                "unexpected observation field: {key}"
            );
        }
        // Value type: observation digest matches owned snapshot, not a live borrow.
        assert_eq!(d.observation_digest, hash_json(obs).unwrap());
    }
}

// ---------------------------------------------------------------------------
// 4. Simultaneous scheduling (ADR-0006)
// ---------------------------------------------------------------------------

#[test]
fn simultaneous_completion_scripted_and_decision_ordering() {
    // Scripted walk completes at t=50; scripted stop also at 50; policy decides at 50.
    // Order: physics (completion) → apply scripted stop → schedule/run decision → inject.
    let mut cfg = base_cfg(80, 10);
    cfg.experiment_id = "simultaneous-edge".into();
    cfg.agents[0].walk_speed_m_s = 1.0;
    cfg.agents[0].script = vec![
        ScriptedActionConfig {
            action_id: "script-walk".into(),
            at_unix_seconds: 0,
            kind: ActionKind::WalkTo {
                x_m: 50.0,
                y_m: 0.0,
            },
        },
        ScriptedActionConfig {
            action_id: "script-stop".into(),
            at_unix_seconds: 50,
            kind: ActionKind::Stop,
        },
    ];
    cfg.agents[0].policy = Some(goal_seek(50.0, 0.0, 50, true, vec![]));

    let r = SimulationEngine::run(&cfg).unwrap();

    // Exactly one decision at t=50 (no zero-time loop).
    let at_50: Vec<_> = r
        .decision_log
        .iter()
        .filter(|d| d.sim_unix_seconds == 50)
        .collect();
    assert_eq!(at_50.len(), 1);

    // Scripted stop completed; agent stationary at goal.
    assert!(r
        .action_events
        .iter()
        .any(|e| { e.action_id == "script-stop" && e.event == ActionEventKind::Completed }));
    assert_eq!(r.agents[0].final_state.position, Position2::new(50.0, 0.0));
    assert_eq!(
        r.agents[0].final_state.movement_status,
        MovementStatus::Stationary
    );

    // No duplicate policy walk execution after already at goal.
    let policy_walks = r
        .action_events
        .iter()
        .filter(|e| e.action_id.starts_with("policy-") && e.action_type == "walk_to")
        .count();
    assert!(
        policy_walks <= 2,
        "unexpected policy walk events: {policy_walks}"
    );
    assert_eq!(at_50[0].outcome, DecisionOutcomeKind::GoalSatisfied);
}

#[test]
fn no_zero_time_decision_loops_under_completion_trigger() {
    let r = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for d in &r.decision_log {
        assert!(seen.insert(d.sim_unix_seconds));
    }
}
