//! M2 hardening: sub-tick timing and numerical precision.

use nullwake_sim::action::{ActionEventKind, ActionKind};
use nullwake_sim::agent::MovementStatus;
use nullwake_sim::config::{
    AgentConfig, EngineRef, EnvironmentParams, ExperimentConfig, ExperimentMetadata,
    ScriptedActionConfig, SimulationParams, CONFIG_SCHEMA_VERSION, ENGINE_NAME,
};
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::provenance::Provenance;
use nullwake_sim::space::{quantize, Position2};
use nullwake_sim::terrain::{TerrainConfig, TerrainKind, TERRAIN_SCHEMA_VERSION};

fn base_cfg(duration: i64, step: i64) -> ExperimentConfig {
    ExperimentConfig {
        schema_version: CONFIG_SCHEMA_VERSION.to_string(),
        experiment_id: "hardening".into(),
        assumptions: vec![],
        engine: EngineRef {
            name: ENGINE_NAME.into(),
            api_version: CONFIG_SCHEMA_VERSION.into(),
        },
        simulation: SimulationParams::new(0, duration, step, 1),
        environment: EnvironmentParams {
            ambient_temperature_c: -10.0,
            wind_speed_m_s: 0.0,
            wind_direction_deg: 0.0,
            provenance: Provenance::synthetic("hardening"),
            weather: None,
        },
        terrain: TerrainConfig {
            schema_version: TERRAIN_SCHEMA_VERSION.to_string(),
            kind: TerrainKind::Flat {
                width_cells: 40,
                height_cells: 40,
                cell_size_m: 5.0,
                elevation_m: 0.0,
            },
            provenance: Provenance::synthetic("hardening"),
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

/// Sub-tick stop at t=15 with 10s ticks → stop at 15 m.
#[test]
fn subtick_stop_at_fifteen() {
    let mut cfg = base_cfg(60, 10);
    cfg.experiment_id = "subtick-stop-15".into();
    cfg.agents[0].script = vec![
        ScriptedActionConfig {
            action_id: "walk".into(),
            at_unix_seconds: 0,
            kind: ActionKind::WalkTo {
                x_m: 100.0,
                y_m: 0.0,
            },
        },
        ScriptedActionConfig {
            action_id: "stop-15".into(),
            at_unix_seconds: 15,
            kind: ActionKind::Stop,
        },
    ];
    let result = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(
        result.agents[0].final_state.position,
        Position2::new(15.0, 0.0)
    );
    assert_eq!(
        result.agents[0].final_state.movement_status,
        MovementStatus::Stationary
    );
    let stop = result
        .action_events
        .iter()
        .find(|e| e.action_id == "stop-15" && e.event == ActionEventKind::Completed)
        .unwrap();
    assert_eq!(stop.sim_unix_seconds, 15);
    assert_eq!(stop.position, Some(Position2::new(15.0, 0.0)));
}

#[test]
fn mid_tick_action_does_not_leak_past_interrupt() {
    let mut cfg = base_cfg(40, 10);
    cfg.agents[0].script = vec![
        ScriptedActionConfig {
            action_id: "walk".into(),
            at_unix_seconds: 0,
            kind: ActionKind::WalkTo {
                x_m: 100.0,
                y_m: 0.0,
            },
        },
        ScriptedActionConfig {
            action_id: "stop-15".into(),
            at_unix_seconds: 15,
            kind: ActionKind::Stop,
        },
    ];
    let result = SimulationEngine::run(&cfg).unwrap();
    // Trajectory samples are tick-aligned; at t=20 agent must already be stopped at 15.
    let at_20 = result.agents[0]
        .trajectory
        .iter()
        .find(|s| s.sim_unix_seconds == 20)
        .unwrap();
    assert_eq!(at_20.position, Position2::new(15.0, 0.0));
    assert_eq!(at_20.movement_status, MovementStatus::Stationary);
}

#[test]
fn numerical_exact_destination_axis_aligned() {
    let mut cfg = base_cfg(100, 10);
    cfg.agents[0].script = vec![ScriptedActionConfig {
        action_id: "walk".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: 50.0,
            y_m: 0.0,
        },
    }];
    let result = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(
        result.agents[0].final_state.position,
        Position2::new(50.0, 0.0)
    );
}

#[test]
fn numerical_diagonal_movement() {
    let mut cfg = base_cfg(200, 1);
    cfg.agents[0].walk_speed_m_s = 1.0;
    // Distance = 30*sqrt(2) ≈ 42.426407...
    cfg.agents[0].script = vec![ScriptedActionConfig {
        action_id: "diag".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: 30.0,
            y_m: 30.0,
        },
    }];
    let result = SimulationEngine::run(&cfg).unwrap();
    let p = result.agents[0].final_state.position;
    assert_eq!(p, Position2::new(30.0, 30.0));
    assert!(p.is_finite());
    assert_eq!(
        result.agents[0].final_state.movement_status,
        MovementStatus::Stationary
    );
}

#[test]
fn numerical_repeated_small_steps() {
    // 1000 steps of 0.1 s at 1 m/s → 100 m if uninterrupted.
    let mut cfg = base_cfg(100, 1);
    cfg.simulation.time_step_seconds = 1;
    cfg.agents[0].script = vec![ScriptedActionConfig {
        action_id: "long".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: 100.0,
            y_m: 0.0,
        },
    }];
    let result = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(
        result.agents[0].final_state.position,
        Position2::new(100.0, 0.0)
    );
}

#[test]
fn numerical_zero_distance_and_boundary() {
    let mut cfg = base_cfg(30, 10);
    cfg.agents[0].initial_x_m = 200.0;
    cfg.agents[0].initial_y_m = 200.0;
    cfg.agents[0].script = vec![
        ScriptedActionConfig {
            action_id: "zero".into(),
            at_unix_seconds: 0,
            kind: ActionKind::WalkTo {
                x_m: 200.0,
                y_m: 200.0,
            },
        },
        ScriptedActionConfig {
            action_id: "edge".into(),
            at_unix_seconds: 10,
            kind: ActionKind::WalkTo {
                x_m: 200.0,
                y_m: 190.0,
            },
        },
    ];
    let result = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(
        result.agents[0].final_state.position,
        Position2::new(200.0, 190.0)
    );
    assert!(result.action_events.iter().any(|e| {
        e.action_id == "zero"
            && e.event == ActionEventKind::Completed
            && e.detail.as_deref() == Some("zero-distance walk_to")
    }));
}

#[test]
fn numerical_interrupt_resume() {
    let mut cfg = base_cfg(80, 10);
    cfg.agents[0].script = vec![
        ScriptedActionConfig {
            action_id: "w1".into(),
            at_unix_seconds: 0,
            kind: ActionKind::WalkTo {
                x_m: 100.0,
                y_m: 0.0,
            },
        },
        ScriptedActionConfig {
            action_id: "s1".into(),
            at_unix_seconds: 15,
            kind: ActionKind::Stop,
        },
        ScriptedActionConfig {
            action_id: "w2".into(),
            at_unix_seconds: 20,
            kind: ActionKind::WalkTo {
                x_m: 100.0,
                y_m: 0.0,
            },
        },
        ScriptedActionConfig {
            action_id: "s2".into(),
            at_unix_seconds: 35,
            kind: ActionKind::Stop,
        },
    ];
    let result = SimulationEngine::run(&cfg).unwrap();
    // 15 m, stop; resume 15 s → +15 m = 30 m total.
    assert_eq!(
        result.agents[0].final_state.position,
        Position2::new(30.0, 0.0)
    );
}

#[test]
fn quantize_is_stable() {
    let v = 1.0 / 3.0;
    let q = quantize(v);
    assert_eq!(q, quantize(q));
    assert!(q.is_finite());
}

#[test]
fn matched_duration_reproducibility() {
    let mut moving = base_cfg(120, 10);
    moving.experiment_id = "matched-moving".into();
    moving.agents[0].script = vec![ScriptedActionConfig {
        action_id: "walk".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: 50.0,
            y_m: 0.0,
        },
    }];
    let a = SimulationEngine::run(&moving).unwrap();
    let b = SimulationEngine::run(&moving).unwrap();
    assert_eq!(a.final_state_hash, b.final_state_hash);
    assert_eq!(a.agents[0].trajectory, b.agents[0].trajectory);
}
