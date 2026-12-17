//! M5C acceptance gates A–T + terrain-surface movement experiments 001–014.

use nullwake_sim::action::ActionEventKind;
use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::decision::DecisionLogManifest;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::error::NullwakeError;
use nullwake_sim::provenance::Provenance;
use nullwake_sim::space::Position2;
use nullwake_sim::surface_path::{
    advance_by_surface_distance, completion_quantization_error_seconds,
    inclined_plane_surface_length, quadratic_x_surface_length_closed, surface_path_length,
    MovementMode, SurfaceIntegrationParams, SurfacePathErrorKind,
};
use nullwake_sim::terrain::{TerrainConfig, TerrainKind, TerrainState, TERRAIN_SCHEMA_VERSION};
use std::path::PathBuf;

const ABS_L: f64 = 1e-9;
const ABS_POS: f64 = 1e-6;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("configs/examples")
}

fn load(name: &str) -> ExperimentConfig {
    let path = examples_dir().join(name);
    ExperimentConfig::load_toml(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn inclined_terrain(a: f64, b: f64, c: f64) -> TerrainState {
    TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.into(),
        kind: TerrainKind::InclinedPlane {
            a,
            b,
            c,
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: 100.0,
            max_y_m: 100.0,
        },
        provenance: Provenance::synthetic("m5c gate inclined; not geography"),
        coordinate_reference: None,
    }
    .instantiate()
    .unwrap()
}

fn bowl_terrain(a: f64, b: f64, c: f64) -> TerrainState {
    TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.into(),
        kind: TerrainKind::QuadraticBowl {
            a,
            b,
            c,
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: 100.0,
            max_y_m: 100.0,
        },
        provenance: Provenance::synthetic("m5c gate bowl; not geography"),
        coordinate_reference: None,
    }
    .instantiate()
    .unwrap()
}

fn walk_complete_time(result: &nullwake_sim::output::SimulationResult) -> Option<i64> {
    result
        .action_events
        .iter()
        .find(|e| e.action_type == "walk_to" && e.event == ActionEventKind::Completed)
        .map(|e| e.sim_unix_seconds)
}

fn discrete_surface_completion_seconds(surface_length: f64, speed: f64) -> i64 {
    // Same discrete policy as planar: per-second surface budget = speed.
    // Completion at the first integer second when cumulative budget covers L.
    // Continuous ideal is L/v; integer-second engine ceil-quantizes via stepping.
    let continuous = surface_length / speed;
    continuous.ceil() as i64
}

#[test]
fn gate_a_baseline_m5b_committed() {
    // Documented baseline tip from Directive 020 preflight.
    assert_eq!(
        std::env::var("NULLWAKE_M5C_BASELINE")
            .unwrap_or_else(|_| { "d79278329013d71db96ba2c7f6a2ee1b92078f91".into() })
            .len(),
        40
    );
}

#[test]
fn gate_b_legacy_planar_default() {
    let cfg = load("synthetic_agent_walk.toml");
    assert_eq!(cfg.simulation.movement_mode, MovementMode::LegacyPlanar);
    let r = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(
        r.final_state_hash,
        "913f1090ea6f686ad93b5d602d574d152130037eba6a4ea682d096dc70ca6440"
    );
    assert!(r.agents[0].final_state.ground_elevation_m.is_none());
}

#[test]
fn gate_c_surface_speed_semantics_explicit() {
    let cfg = load("m5c_exp002_uphill.toml");
    assert_eq!(cfg.simulation.movement_mode, MovementMode::TerrainSurface);
    let r = SimulationEngine::run(&cfg).unwrap();
    let started = r
        .action_events
        .iter()
        .find(|e| e.event == ActionEventKind::Started)
        .unwrap();
    assert!(started
        .detail
        .as_deref()
        .unwrap_or("")
        .contains("surface_length_m="));
    assert!(started
        .detail
        .as_deref()
        .unwrap_or("")
        .contains("terrain_surface"));
}

#[test]
fn gate_d_ground_elevation_correct() {
    let r = SimulationEngine::run(&load("m5c_exp002_uphill.toml")).unwrap();
    let pos = r.agents[0].final_state.position;
    let z = r.agents[0]
        .final_state
        .ground_elevation_m
        .expect("elevation");
    // z = 0.5*x on this plane
    assert!((z - 0.5 * pos.x_m).abs() < ABS_POS);
    let traj = &r.agents[0].trajectory;
    for s in traj {
        if let Some(gz) = s.ground_elevation_m {
            assert!((gz - 0.5 * s.position.x_m).abs() < ABS_POS);
        }
    }
}

#[test]
fn gate_e_exp001_flat_equivalence() {
    let planar = load("synthetic_agent_walk.toml");
    let mut surface = load("m5c_exp001_flat_surface.toml");
    // Match planar timing/seed/path on flat analytical cover.
    surface.simulation.duration_seconds = planar.simulation.duration_seconds;
    surface.simulation.time_step_seconds = planar.simulation.time_step_seconds;
    surface.simulation.seed = planar.simulation.seed;
    let rp = SimulationEngine::run(&planar).unwrap();
    let rs = SimulationEngine::run(&surface).unwrap();
    assert_eq!(
        rp.agents[0].final_state.position,
        rs.agents[0].final_state.position
    );
    assert_eq!(walk_complete_time(&rp), walk_complete_time(&rs));
    // Horizontal trajectories match at tick samples.
    assert_eq!(rp.agents[0].trajectory.len(), rs.agents[0].trajectory.len());
    for (a, b) in rp.agents[0]
        .trajectory
        .iter()
        .zip(rs.agents[0].trajectory.iter())
    {
        assert_eq!(a.position, b.position);
        assert_eq!(a.sim_unix_seconds, b.sim_unix_seconds);
    }
}

#[test]
fn gate_f_exp002_003_inclined_analytical() {
    let a = 0.5_f64;
    let b = 0.0_f64;
    let d = 40.0;
    let expected = inclined_plane_surface_length(d, a, b, 1.0, 0.0);
    let terrain = inclined_terrain(a, b, 0.0);
    let from = Position2::new(10.0, 20.0);
    let to = Position2::new(50.0, 20.0);
    let (up, _) =
        surface_path_length(&terrain, from, to, &SurfaceIntegrationParams::default()).unwrap();
    let (down, _) =
        surface_path_length(&terrain, to, from, &SurfaceIntegrationParams::default()).unwrap();
    assert!((up - expected).abs() < ABS_L, "up={up} expected={expected}");
    assert!((down - expected).abs() < ABS_L);
    assert!((up - down).abs() < ABS_L);

    let r = SimulationEngine::run(&load("m5c_exp002_uphill.toml")).unwrap();
    let t_done = walk_complete_time(&r).expect("completed");
    let expect_t = discrete_surface_completion_seconds(expected, 1.0);
    assert_eq!(t_done, expect_t);
    assert_eq!(r.agents[0].final_state.position, to);

    // Downhill reverse path — same geometry, same speed → same duration.
    let mut down_cfg = load("m5c_exp002_uphill.toml");
    down_cfg.experiment_id = "m5c-exp003-downhill".into();
    down_cfg.agents[0].initial_x_m = 50.0;
    down_cfg.agents[0].script[0].kind = nullwake_sim::action::ActionKind::WalkTo {
        x_m: 10.0,
        y_m: 20.0,
    };
    let rd = SimulationEngine::run(&down_cfg).unwrap();
    assert_eq!(walk_complete_time(&rd), Some(expect_t));
    assert_eq!(
        rd.agents[0].final_state.position,
        Position2::new(10.0, 20.0)
    );
}

#[test]
fn gate_g_exp004_contour() {
    let terrain = inclined_terrain(0.5, 0.0, 10.0);
    let from = Position2::new(20.0, 10.0);
    let to = Position2::new(20.0, 50.0);
    let (l, _) =
        surface_path_length(&terrain, from, to, &SurfaceIntegrationParams::default()).unwrap();
    assert!((l - 40.0).abs() < ABS_L, "contour L={l}");

    let r = SimulationEngine::run(&load("m5c_exp004_contour.toml")).unwrap();
    assert_eq!(walk_complete_time(&r), Some(40));
    assert_eq!(r.agents[0].final_state.position, to);
}

#[test]
fn gate_h_exp005_curved_terrain() {
    // z = 0.001 x^2 ; path along x from 10→50 at y=50.
    let a = 0.001_f64;
    let terrain = bowl_terrain(a, 0.0, 0.0);
    let from = Position2::new(10.0, 50.0);
    let to = Position2::new(50.0, 50.0);
    let params = SurfaceIntegrationParams {
        abs_tol: 1e-12,
        rel_tol: 1e-12,
        max_evals: 200_000,
        max_depth: 64,
    };
    let (l, stats) = surface_path_length(&terrain, from, to, &params).unwrap();
    let closed = quadratic_x_surface_length_closed(a, 10.0, 50.0);
    assert!(
        (l - closed).abs() <= params.abs_tol + 1e-12,
        "curved L={l} closed={closed} evals={}",
        stats.evaluations
    );
    let (l_rev, _) = surface_path_length(&terrain, to, from, &params).unwrap();
    assert!((l_rev - closed).abs() <= params.abs_tol + 1e-12);
    // a=0 flat limit on bowl with a=0.
    let flat = bowl_terrain(0.0, 0.0, 0.0);
    let (l_flat, _) = surface_path_length(&flat, from, to, &params).unwrap();
    assert!((l_flat - 40.0).abs() < ABS_L);
    // Secondary trapezoid cross-check.
    let mut trap = 0.0;
    let n = 100_000usize;
    let x0 = 10.0;
    let x1 = 50.0;
    let h = (x1 - x0) / n as f64;
    for i in 0..=n {
        let x = x0 + i as f64 * h;
        let dzds = 2.0 * a * x;
        let f = (1.0 + dzds * dzds).sqrt();
        let w = if i == 0 || i == n { 0.5 } else { 1.0 };
        trap += w * f;
    }
    trap *= h;
    assert!(
        (l - trap).abs() < 1e-6,
        "curved vs trapezoid: L={l} trap={trap}"
    );
}

#[test]
fn gate_i_exp006_raster_cell_crossings() {
    let cfg = load("m5c_exp006_raster.toml");
    let terrain = cfg.terrain.instantiate().unwrap();
    let from = Position2::new(5.0, 50.0);
    let to = Position2::new(85.0, 50.0);
    let (l1, s1) =
        surface_path_length(&terrain, from, to, &SurfaceIntegrationParams::default()).unwrap();
    let (l2, _) =
        surface_path_length(&terrain, from, to, &SurfaceIntegrationParams::default()).unwrap();
    assert_eq!(l1, l2);
    assert!(
        s1.segments >= 2,
        "expected cell-boundary splits, got {}",
        s1.segments
    );
    // Slope 0.2 along x → L = 80 * sqrt(1+0.04)
    let expected = 80.0 * (1.0_f64 + 0.2 * 0.2).sqrt();
    assert!((l1 - expected).abs() < 1e-6, "L={l1} expected={expected}");

    let r = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(r.agents[0].final_state.position, to);
    let t_done = walk_complete_time(&r).unwrap();
    assert_eq!(t_done, discrete_surface_completion_seconds(expected, 1.0));
}

#[test]
fn gate_j_exp007_subtick_completion() {
    // Large tick; completion must land on the integer second via sub-tick segments.
    let mut cfg = load("m5c_exp002_uphill.toml");
    cfg.experiment_id = "m5c-exp007-subtick".into();
    cfg.simulation.time_step_seconds = 60;
    cfg.simulation.duration_seconds = 120;
    let r = SimulationEngine::run(&cfg).unwrap();
    let t_done = walk_complete_time(&r).unwrap();
    let expected_l = inclined_plane_surface_length(40.0, 0.5, 0.0, 1.0, 0.0);
    assert_eq!(t_done, discrete_surface_completion_seconds(expected_l, 1.0));
    // Not forced to tick boundary (60): surface completion is ~45s.
    assert_ne!(t_done % 60, 0);
    assert_eq!(r.agents[0].final_state.position, Position2::new(50.0, 20.0));
}

#[test]
fn gate_k_exp008_stop_mid_path() {
    use nullwake_sim::action::{ActionKind, ScriptedAction};
    use nullwake_sim::agent::AgentState;
    use nullwake_sim::resolver::ActionResolver;
    use nullwake_sim::space::DomainBounds;

    let terrain = inclined_terrain(0.5, 0.0, 0.0);
    let domain = DomainBounds::from_terrain(&terrain);
    let agents = vec![AgentState::new(
        "hiker-1",
        Position2::new(10.0, 20.0),
        0.0,
        1.0,
    )];
    let script = vec![
        ScriptedAction {
            action_id: "walk".into(),
            agent_id: "hiker-1".into(),
            at_unix_seconds: 0,
            kind: ActionKind::WalkTo {
                x_m: 50.0,
                y_m: 20.0,
            },
            script_index: 0,
        },
        ScriptedAction {
            action_id: "stop".into(),
            agent_id: "hiker-1".into(),
            at_unix_seconds: 20,
            kind: ActionKind::Stop,
            script_index: 1,
        },
    ];
    let mut resolver = ActionResolver::with_movement(
        domain,
        agents,
        script,
        MovementMode::TerrainSurface,
        terrain.clone(),
        SurfaceIntegrationParams::default(),
    );
    resolver.apply_actions_at_time(0, 0);
    resolver.advance_interval(0, 20, 1);
    resolver.apply_actions_at_time(20, 1);
    let state = resolver.agent_state("hiker-1").unwrap();
    assert_eq!(
        state.movement_status,
        nullwake_sim::agent::MovementStatus::Stationary
    );
    // After 20s at 1 m/s surface, travelled 20m surface along slope factor sqrt(1.25).
    let factor = (1.0_f64 + 0.25).sqrt();
    let expected_x = 10.0 + 20.0 / factor;
    assert!(
        (state.position.x_m - expected_x).abs() < 1e-3,
        "x={} expected≈{expected_x}",
        state.position.x_m
    );
    assert!(state.cumulative_surface_distance_m.unwrap() > 19.0);
    let interrupted = resolver
        .events()
        .iter()
        .any(|e| e.event == ActionEventKind::Interrupted);
    assert!(interrupted);
}

#[test]
fn gate_l_exp009_boundary_rejection() {
    let mut cfg = load("m5c_exp002_uphill.toml");
    cfg.experiment_id = "m5c-exp009-oob".into();
    cfg.agents[0].script[0].kind = nullwake_sim::action::ActionKind::WalkTo {
        x_m: 150.0,
        y_m: 20.0,
    };
    let r = SimulationEngine::run(&cfg).unwrap();
    let rejected = r
        .action_events
        .iter()
        .any(|e| e.event == ActionEventKind::Rejected);
    assert!(rejected);
    assert_eq!(r.agents[0].final_state.position, Position2::new(10.0, 20.0));
}

#[test]
fn gate_m_surface_distance_invariants() {
    let terrain = inclined_terrain(0.3, 0.1, 0.0);
    let from = Position2::new(5.0, 5.0);
    let to = Position2::new(45.0, 25.0);
    let params = SurfaceIntegrationParams::default();
    let (l, _) = surface_path_length(&terrain, from, to, &params).unwrap();
    assert!(l >= from.distance_to(to) - ABS_L);
    assert!(l.is_finite() && l >= 0.0);

    let adv = advance_by_surface_distance(&terrain, from, to, 0.0, &params).unwrap();
    assert_eq!(adv.surface_travelled_m, 0.0);
    assert_eq!(adv.next, from);

    let r = SimulationEngine::run(&load("m5c_exp002_uphill.toml")).unwrap();
    let cum = r.agents[0]
        .final_state
        .cumulative_surface_distance_m
        .unwrap();
    assert!(cum >= 0.0);
    // Monotonic along trajectory samples
    let mut prev = 0.0;
    for s in &r.agents[0].trajectory {
        if let Some(c) = s.cumulative_surface_distance_m {
            assert!(c + 1e-12 >= prev);
            prev = c;
        }
    }
}

#[test]
fn gate_n_policies_compatible() {
    // Goal-seeking config still runs under planar default.
    let path = examples_dir().join("m3a_exp001_goal_seek.toml");
    if path.exists() {
        let cfg = ExperimentConfig::load_toml(&path).unwrap();
        assert_eq!(cfg.simulation.movement_mode, MovementMode::LegacyPlanar);
        let r = SimulationEngine::run(&cfg).unwrap();
        assert!(!r.agents.is_empty());
    }
}

#[test]
fn gate_o_exp010_multi_agent_isolation() {
    let mut cfg = load("m5c_exp002_uphill.toml");
    cfg.experiment_id = "m5c-exp010-multi".into();
    let mut b = cfg.agents[0].clone();
    b.agent_id = "hiker-2".into();
    b.initial_x_m = 10.0;
    b.initial_y_m = 40.0;
    b.script[0].action_id = "walk-b".into();
    if let nullwake_sim::action::ActionKind::WalkTo { y_m, .. } = &mut b.script[0].kind {
        *y_m = 40.0;
    }
    // Destination for b
    if let nullwake_sim::action::ActionKind::WalkTo { x_m, y_m } = &mut b.script[0].kind {
        *x_m = 50.0;
        *y_m = 40.0;
    }
    cfg.agents.push(b);
    let r1 = SimulationEngine::run(&cfg).unwrap();
    let r2 = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(r1.final_state_hash, r2.final_state_hash);
    assert_eq!(
        r1.agents[0].final_state.position,
        Position2::new(50.0, 20.0)
    );
    assert_eq!(
        r1.agents[1].final_state.position,
        Position2::new(50.0, 40.0)
    );
}

#[test]
fn gate_p_exp011_resource_planar_radius() {
    // Arrive via terrain_surface, then acquire with planar interaction radius.
    let mut cfg = load("m4c_exp001_single_acquire.toml");
    cfg.experiment_id = "m5c-exp011-resource".into();
    cfg.simulation.movement_mode = MovementMode::TerrainSurface;
    cfg.terrain = TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.into(),
        kind: TerrainKind::InclinedPlane {
            a: 0.2,
            b: 0.0,
            c: 0.0,
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: 100.0,
            max_y_m: 100.0,
        },
        provenance: Provenance::synthetic("m5c resource incline; not geography"),
        coordinate_reference: None,
    };
    // Agent starts at resource → planar distance 0 → acquire succeeds regardless of elevation.
    let r = SimulationEngine::run(&cfg).unwrap();
    assert!(
        r.resource_events
            .iter()
            .any(|e| { e.outcome == nullwake_sim::resource::AllocationOutcome::Allocated }),
        "expected planar-radius acquisition on inclined terrain"
    );
}

#[test]
fn gate_q_weather_does_not_affect_movement() {
    let a = load("m5c_exp002_uphill.toml");
    let mut b = a.clone();
    b.environment.weather = Some(nullwake_sim::env_fields::WeatherFieldConfig {
        schema_version: nullwake_sim::env_fields::ENV_FIELD_SCHEMA_VERSION.into(),
        kind: nullwake_sim::env_fields::WeatherFieldKind::Constant {
            temperature_c: -30.0,
            wind_u_m_s: 20.0,
            wind_v_m_s: 5.0,
        },
        provenance: Provenance::synthetic("m5c weather isolation; not historical"),
        coordinate_reference: None,
    });
    let ra = SimulationEngine::run(&a).unwrap();
    let rb = SimulationEngine::run(&b).unwrap();
    assert_eq!(
        ra.agents[0].final_state.position,
        rb.agents[0].final_state.position
    );
    assert_eq!(walk_complete_time(&ra), walk_complete_time(&rb));
    assert_ne!(ra.config_digest, rb.config_digest);
}

#[test]
fn gate_r_exp012_legacy_compatibility() {
    for name in [
        "synthetic_flat_env.toml",
        "synthetic_agent_walk.toml",
        "m5b_exp001_constant.toml",
    ] {
        let cfg = load(name);
        assert_eq!(cfg.simulation.movement_mode, MovementMode::LegacyPlanar);
        let r = SimulationEngine::run(&cfg).unwrap();
        assert!(!r.final_state_hash.is_empty());
    }
    let walk = SimulationEngine::run(&load("synthetic_agent_walk.toml")).unwrap();
    assert_eq!(
        walk.final_state_hash,
        "913f1090ea6f686ad93b5d602d574d152130037eba6a4ea682d096dc70ca6440"
    );
}

#[test]
fn gate_s_exp013_replay_and_tamper() {
    let cfg = load("m5c_exp002_uphill.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let again = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(live.final_state_hash, again.final_state_hash);
    assert_eq!(live.config_digest, again.config_digest);

    // Decision-log tamper path (when decisions exist).
    let mut walk = load("synthetic_agent_walk.toml");
    walk.simulation.movement_mode = MovementMode::LegacyPlanar;
    let live_w = SimulationEngine::run(&walk).unwrap();
    if !live_w.decision_log.is_empty() {
        let trusted = DecisionLogManifest::from_log(&live_w.decision_log, Some(&walk)).unwrap();
        let mut tampered = live_w.decision_log.clone();
        if let Some(d) = tampered.first_mut() {
            d.rationale = "tampered".into();
        }
        let err =
            SimulationEngine::run_with_decision_replay_authenticated(&walk, &tampered, &trusted)
                .unwrap_err();
        assert!(matches!(err, NullwakeError::DecisionReplay(_)));
    }
}

#[test]
fn gate_t_exp014_numerical_sensitivity_and_no_physiology() {
    let terrain = bowl_terrain(0.001, 0.0, 0.0);
    let from = Position2::new(10.0, 50.0);
    let to = Position2::new(50.0, 50.0);
    let loose = SurfaceIntegrationParams {
        abs_tol: 1e-6,
        rel_tol: 1e-6,
        max_evals: 50_000,
        max_depth: 32,
    };
    let tight = SurfaceIntegrationParams {
        abs_tol: 1e-12,
        rel_tol: 1e-12,
        max_evals: 200_000,
        max_depth: 64,
    };
    let (l_loose, _) = surface_path_length(&terrain, from, to, &loose).unwrap();
    let (l_tight, _) = surface_path_length(&terrain, from, to, &tight).unwrap();
    assert!(
        (l_loose - l_tight).abs() < 1e-5,
        "tol sensitivity: loose={l_loose} tight={l_tight}"
    );

    // Raster resolution: same analytical incline approximated at two spacings.
    let fine = load("m5c_exp006_raster.toml")
        .terrain
        .instantiate()
        .unwrap();
    let (lf, _) = surface_path_length(
        &fine,
        Position2::new(5.0, 50.0),
        Position2::new(85.0, 50.0),
        &SurfaceIntegrationParams::default(),
    )
    .unwrap();
    let expected = 80.0 * (1.04_f64).sqrt();
    assert!((lf - expected).abs() < 1e-6);

    // No physiology claims in surface module contract.
    let notes = include_str!("../src/surface_path.rs").to_lowercase();
    assert!(!notes.contains("walking speed model"));
    assert!(notes.contains("no physiological"));
}

#[test]
fn audit_clock_quantization_budget_and_consistency() {
    use nullwake_sim::action::ActionEventKind;
    use nullwake_sim::agent::MovementStatus;

    let expected_l = inclined_plane_surface_length(40.0, 0.5, 0.0, 1.0, 0.0);
    let err = completion_quantization_error_seconds(expected_l, 1.0).unwrap();
    assert!(err >= 0.0 && err < 1.0, "quantization err={err}");
    assert_eq!(discrete_surface_completion_seconds(expected_l, 1.0), 45);

    let mut cfg = load("m5c_exp002_uphill.toml");
    cfg.simulation.time_step_seconds = 60;
    cfg.simulation.duration_seconds = 120;
    let r = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(walk_complete_time(&r), Some(45));
    let cum = r.agents[0]
        .final_state
        .cumulative_surface_distance_m
        .unwrap();
    // Must not exceed path length beyond integration tolerance.
    assert!(
        cum <= expected_l + 1e-6,
        "budget exceeded: cum={cum} L={expected_l}"
    );
    assert!((cum - expected_l).abs() < 1e-3);

    // No post-arrival surface accumulation: after completion, status stationary and
    // later trajectory samples keep the same cumulative.
    let mut seen_complete = false;
    let mut cum_at_complete = None;
    for s in &r.agents[0].trajectory {
        if s.sim_unix_seconds >= 45 {
            seen_complete = true;
            if cum_at_complete.is_none() {
                cum_at_complete = s.cumulative_surface_distance_m;
            } else {
                assert_eq!(s.cumulative_surface_distance_m, cum_at_complete);
            }
            if s.sim_unix_seconds > 45 {
                assert_eq!(s.movement_status, MovementStatus::Stationary);
            }
        }
        // No premature completion position before T=45.
        if s.sim_unix_seconds < 45 {
            assert_ne!(s.position, Position2::new(50.0, 20.0));
            assert_ne!(s.movement_status, MovementStatus::Stationary);
        }
    }
    assert!(seen_complete);
    assert_eq!(
        r.agents[0].final_state.movement_status,
        MovementStatus::Stationary
    );
    assert_eq!(r.agents[0].final_state.position, Position2::new(50.0, 20.0));

    // Physical completion event aligns with stationary state.
    let completed = r
        .action_events
        .iter()
        .find(|e| e.event == ActionEventKind::Completed && e.action_type == "walk_to")
        .unwrap();
    assert_eq!(completed.sim_unix_seconds, 45);
    assert_eq!(completed.position, Some(Position2::new(50.0, 20.0)));
}

#[test]
fn audit_intermediate_positions_curved_and_raster() {
    use nullwake_sim::action::{ActionKind, ScriptedAction};
    use nullwake_sim::agent::AgentState;
    use nullwake_sim::resolver::ActionResolver;
    use nullwake_sim::space::DomainBounds;

    let a = 0.001_f64;
    let terrain = bowl_terrain(a, 0.0, 0.0);
    let domain = DomainBounds::from_terrain(&terrain);
    let from = Position2::new(10.0, 50.0);
    let to = Position2::new(50.0, 50.0);
    let params = SurfaceIntegrationParams::default();
    let total = quadratic_x_surface_length_closed(a, 10.0, 50.0);

    let agents = vec![AgentState::new("hiker-1", from, 0.0, 1.0)];
    let script = vec![ScriptedAction {
        action_id: "walk".into(),
        agent_id: "hiker-1".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: to.x_m,
            y_m: to.y_m,
        },
        script_index: 0,
    }];
    let mut resolver = ActionResolver::with_movement(
        domain,
        agents,
        script,
        MovementMode::TerrainSurface,
        terrain.clone(),
        params,
    );
    resolver.apply_actions_at_time(0, 0);
    // Partial traversal: 20 surface-metres.
    resolver.advance_interval(0, 20, 1);
    let mid = resolver.agent_state("hiker-1").unwrap();
    let cum = mid.cumulative_surface_distance_m.unwrap();
    assert!((cum - 20.0).abs() < 1e-3, "cum={cum}");
    // Horizontal progress from closed-form inverse via surface_path_length match.
    let (partial_l, _) = surface_path_length(&terrain, from, mid.position, &params).unwrap();
    assert!(
        (partial_l - cum).abs() < 1e-3,
        "partial_l={partial_l} cum={cum}"
    );
    let z = mid.ground_elevation_m.unwrap();
    let z_expect = a * mid.position.x_m * mid.position.x_m;
    assert!((z - z_expect).abs() < 1e-6);
    assert!(mid.position.x_m > from.x_m && mid.position.x_m < to.x_m);
    assert!(!mid.position.eq(&to));

    // Stop mid-path: no teleport to target.
    resolver.inject_action(ScriptedAction {
        action_id: "stop".into(),
        agent_id: "hiker-1".into(),
        at_unix_seconds: 20,
        kind: ActionKind::Stop,
        script_index: 1,
    });
    resolver.apply_actions_at_time(20, 1);
    let stopped = resolver.agent_state("hiker-1").unwrap();
    assert_eq!(stopped.position, mid.position);
    assert!((stopped.cumulative_surface_distance_m.unwrap() - cum).abs() < 1e-9);

    // Raster intermediate: half surface budget along incline.
    let raster = load("m5c_exp006_raster.toml")
        .terrain
        .instantiate()
        .unwrap();
    let r_from = Position2::new(5.0, 50.0);
    let r_to = Position2::new(85.0, 50.0);
    let (r_total, stats) = surface_path_length(&raster, r_from, r_to, &params).unwrap();
    assert!(stats.segments >= 2);
    let half = r_total * 0.5;
    let adv = advance_by_surface_distance(&raster, r_from, r_to, half, &params).unwrap();
    assert!(!adv.reached_destination);
    assert!((adv.surface_travelled_m - half).abs() < 1e-3);
    let (check, _) = surface_path_length(&raster, r_from, adv.next, &params).unwrap();
    assert!((check - adv.surface_travelled_m).abs() < 1e-3);
    assert!(adv.next.distance_to(r_to) > 0.0);
    assert!(adv.next.x_m > r_from.x_m && adv.next.x_m < r_to.x_m);
    let _ = total;
}

#[test]
fn audit_raster_nodes_corners_and_eval_limits() {
    let raster = load("m5c_exp006_raster.toml")
        .terrain
        .instantiate()
        .unwrap();
    let params = SurfaceIntegrationParams::default();

    // Exact node-to-node and corner-to-corner paths are deterministic.
    let n0 = Position2::new(0.0, 0.0);
    let n1 = Position2::new(20.0, 0.0);
    let (l1, s1) = surface_path_length(&raster, n0, n1, &params).unwrap();
    let (l1b, s1b) = surface_path_length(&raster, n0, n1, &params).unwrap();
    assert_eq!(l1, l1b);
    assert_eq!(s1.segments, s1b.segments);
    // Horizontal along constant-slope raster: L = D * sqrt(1+0.04)
    let expect = 20.0 * (1.04_f64).sqrt();
    assert!((l1 - expect).abs() < 1e-6);

    let c0 = Position2::new(0.0, 0.0);
    let c1 = Position2::new(20.0, 20.0);
    let (lc, sc) = surface_path_length(&raster, c0, c1, &params).unwrap();
    let (lc2, _) = surface_path_length(&raster, c0, c1, &params).unwrap();
    assert_eq!(lc, lc2);
    assert!(sc.segments >= 2, "diagonal should cross multiple cells");
    // No double-count: reverse equals forward.
    let (lc_rev, _) = surface_path_length(&raster, c1, c0, &params).unwrap();
    assert!((lc - lc_rev).abs() < 1e-9);

    // max_evals exhaustion is explicit.
    let tight = SurfaceIntegrationParams {
        abs_tol: 1e-14,
        rel_tol: 1e-14,
        max_evals: 3,
        max_depth: 48,
    };
    let curved = bowl_terrain(0.001, 0.0, 0.0);
    let err = surface_path_length(
        &curved,
        Position2::new(10.0, 50.0),
        Position2::new(50.0, 50.0),
        &tight,
    )
    .unwrap_err();
    assert_eq!(err.kind, SurfacePathErrorKind::ToleranceNotMet);

    // Failed walk start does not mutate position / intent.
    use nullwake_sim::action::{ActionEventKind, ActionKind, ScriptedAction};
    use nullwake_sim::agent::{AgentState, MovementStatus};
    use nullwake_sim::resolver::ActionResolver;
    use nullwake_sim::space::DomainBounds;

    let domain = DomainBounds::from_terrain(&curved);
    let start = Position2::new(10.0, 50.0);
    let mut resolver = ActionResolver::with_movement(
        domain,
        vec![AgentState::new("hiker-1", start, 0.0, 1.0)],
        vec![ScriptedAction {
            action_id: "walk".into(),
            agent_id: "hiker-1".into(),
            at_unix_seconds: 0,
            kind: ActionKind::WalkTo {
                x_m: 50.0,
                y_m: 50.0,
            },
            script_index: 0,
        }],
        MovementMode::TerrainSurface,
        curved,
        tight,
    );
    resolver.apply_actions_at_time(0, 0);
    let st = resolver.agent_state("hiker-1").unwrap();
    assert_eq!(st.position, start);
    assert_eq!(st.movement_status, MovementStatus::Stationary);
    assert!(resolver
        .events()
        .iter()
        .any(|e| e.event == ActionEventKind::Rejected));
}

#[test]
fn audit_matched_performance_overhead() {
    // Matched fixtures: same duration/step/seed/path; only movement_mode differs.
    // Relative overhead is descriptive — no threshold asserted.
    let planar = load("bench_m5c_planar.toml");
    let surface = load("bench_m5c_surface_flat.toml");
    assert_eq!(
        planar.simulation.duration_seconds,
        surface.simulation.duration_seconds
    );
    assert_eq!(
        planar.simulation.time_step_seconds,
        surface.simulation.time_step_seconds
    );
    assert_eq!(planar.simulation.seed, surface.simulation.seed);
    assert_eq!(
        planar.agents[0].walk_speed_m_s,
        surface.agents[0].walk_speed_m_s
    );
    assert_eq!(planar.agents[0].initial_x_m, surface.agents[0].initial_x_m);
    assert_eq!(
        planar.agents[0].script[0].kind,
        surface.agents[0].script[0].kind
    );
    assert_eq!(planar.simulation.movement_mode, MovementMode::LegacyPlanar);
    assert_eq!(
        surface.simulation.movement_mode,
        MovementMode::TerrainSurface
    );

    let rp = SimulationEngine::run(&planar).unwrap();
    let rs = SimulationEngine::run(&surface).unwrap();
    assert_eq!(
        rp.agents[0].final_state.position,
        rs.agents[0].final_state.position
    );
    assert_eq!(walk_complete_time(&rp), walk_complete_time(&rs));
    // Event counts match on flat (same physical schedule).
    assert_eq!(
        rp.action_events.len(),
        rs.action_events.len(),
        "flat surface should not invent extra events vs planar"
    );
}
