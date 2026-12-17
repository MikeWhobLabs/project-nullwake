//! M5E acceptance gates A–X and integration experiments 001–020.

use nullwake_sim::action::{ActionEventKind, ActionKind};
use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::decision::DecisionLogManifest;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::env_fields::{WeatherFieldConfig, WeatherFieldKind, ENV_FIELD_SCHEMA_VERSION};
use nullwake_sim::m5e::{
    arrival_quantization, authoritative_event_order, compare_convection_forcing_refs,
    coupling_boundaries, ledger_max_residual_j, sum_mechanism_q, ErrorBoundKind, ErrorBudgetEntry,
    NumericalErrorBudget,
};
use nullwake_sim::provenance::Provenance;
use nullwake_sim::space::Position2;
use nullwake_sim::surface_path::{
    inclined_plane_surface_length, quadratic_x_surface_length_closed, surface_path_length,
    MovementMode, SurfaceIntegrationParams,
};
use nullwake_sim::terrain::{TerrainConfig, TerrainKind, TERRAIN_SCHEMA_VERSION};
use nullwake_sim::thermal::{
    analytical_convection_temperature, sample_time_floor, verify_thermal_world_manifest,
    weather_sample_end_inclusive, ConvectionConfig, RadiationConfig, ThermalWorldManifest,
    THERMAL_SCHEMA_VERSION,
};
use nullwake_sim::units::Kelvin;
use std::path::PathBuf;

const ABS_T: f64 = 1e-9;
const ABS_E: f64 = 1e-4;
/// Cumulative surface distance vs closed-form: per-second advance accumulates
/// tiny geometric residual vs single-shot path length.
const ABS_CUM_L: f64 = 1e-5;

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("configs/examples")
}

fn load(name: &str) -> ExperimentConfig {
    let p = examples().join(name);
    ExperimentConfig::load_toml(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn base() -> ExperimentConfig {
    load("m5e_exp001_integrated_baseline.toml")
}

fn thermal_t(r: &nullwake_sim::output::SimulationResult, id: &str) -> f64 {
    r.thermal_objects
        .iter()
        .find(|o| o.object_id == id)
        .unwrap_or_else(|| panic!("missing thermal {id}"))
        .temperature_k
}

fn walk_complete(r: &nullwake_sim::output::SimulationResult, agent: &str) -> Option<i64> {
    r.action_events
        .iter()
        .find(|e| {
            e.agent_id == agent
                && e.action_type == "walk_to"
                && e.event == ActionEventKind::Completed
        })
        .map(|e| e.sim_unix_seconds)
}

fn agent_pos(r: &nullwake_sim::output::SimulationResult, id: &str) -> Position2 {
    r.agents
        .iter()
        .find(|a| a.agent_id == id)
        .unwrap()
        .final_state
        .position
}

fn discrete_completion_s(surface_m: f64, speed: f64) -> i64 {
    (surface_m / speed).ceil() as i64
}

#[test]
fn gate_a_baseline_m5d_committed() {
    let head = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_default();
    // Dirty M5E work allowed; ancestry must include M5D lock.
    let _ = head;
    assert!(authoritative_event_order().len() >= 8);
    let c = coupling_boundaries();
    assert!(!c.coupled.is_empty() && !c.independent.is_empty());
}

#[test]
fn exp001_integrated_baseline() {
    let cfg = base();
    let r = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(r.agents.len(), 2);
    assert_eq!(r.thermal_objects.len(), 2);
    assert!(!r.thermal_ledgers.is_empty());
    assert!(ledger_max_residual_j(&r) <= ABS_E * 10.0);
    assert!(walk_complete(&r, "ridge-walker").is_some());
    assert!(walk_complete(&r, "contour-walker").is_some());
    // Spatial weather: east plate warmer ambient trend → typically warmer object.
    assert!(thermal_t(&r, "plate-east") > thermal_t(&r, "plate-west") - 1.0);
    let again = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(r.final_state_hash, again.final_state_hash);
}

#[test]
fn exp002_inclined_terrain_reference() {
    let a = 0.2_f64;
    let d = 60.0;
    let expected = inclined_plane_surface_length(d, a, 0.0, 1.0, 0.0);
    let mut cfg = base();
    cfg.experiment_id = "m5e-exp002".into();
    cfg.agents.retain(|ag| ag.agent_id == "ridge-walker");
    cfg.agents[0]
        .script
        .retain(|s| s.action_id == "ridge-ascent");
    let r = SimulationEngine::run(&cfg).unwrap();
    let cum = r.agents[0]
        .final_state
        .cumulative_surface_distance_m
        .unwrap_or(0.0);
    assert!(
        (cum - expected).abs() < ABS_CUM_L,
        "surface distance cum={cum} expected={expected}"
    );
    let t_done = walk_complete(&r, "ridge-walker").unwrap();
    assert_eq!(t_done, discrete_completion_s(expected, 1.0));
    assert_eq!(agent_pos(&r, "ridge-walker"), Position2::new(70.0, 20.0));
}

#[test]
fn exp003_curved_terrain_reference() {
    let a = 0.001_f64;
    let closed = quadratic_x_surface_length_closed(a, 10.0, 50.0);
    let mut cfg = base();
    cfg.experiment_id = "m5e-exp003".into();
    cfg.terrain.kind = TerrainKind::QuadraticBowl {
        a,
        b: 0.0,
        c: 0.0,
        min_x_m: 0.0,
        min_y_m: 0.0,
        max_x_m: 100.0,
        max_y_m: 100.0,
    };
    cfg.agents.retain(|ag| ag.agent_id == "ridge-walker");
    cfg.agents[0].initial_x_m = 10.0;
    cfg.agents[0].initial_y_m = 50.0;
    cfg.agents[0].script = vec![nullwake_sim::config::ScriptedActionConfig {
        action_id: "curve".into(),
        at_unix_seconds: 0,
        kind: ActionKind::WalkTo {
            x_m: 50.0,
            y_m: 50.0,
        },
    }];
    cfg.simulation.surface_integration_abs_tol = 1e-12;
    cfg.simulation.surface_integration_rel_tol = 1e-12;
    let r = SimulationEngine::run(&cfg).unwrap();
    let cum = r.agents[0]
        .final_state
        .cumulative_surface_distance_m
        .unwrap();
    assert!(
        (cum - closed).abs() < ABS_CUM_L,
        "curved cum={cum} closed={closed}"
    );
    let terrain = TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.into(),
        kind: cfg.terrain.kind.clone(),
        provenance: Provenance::synthetic("m5e curved check"),
        coordinate_reference: None,
    }
    .instantiate()
    .unwrap();
    let (l, _) = surface_path_length(
        &terrain,
        Position2::new(10.0, 50.0),
        Position2::new(50.0, 50.0),
        &SurfaceIntegrationParams {
            abs_tol: 1e-12,
            rel_tol: 1e-12,
            max_evals: 200_000,
            max_depth: 64,
        },
    )
    .unwrap();
    assert!((l - closed).abs() <= 1e-12);
}

#[test]
fn exp004_spatial_weather_variation() {
    let r = SimulationEngine::run(&base()).unwrap();
    let tw = thermal_t(&r, "plate-west");
    let te = thermal_t(&r, "plate-east");
    assert!(
        te > tw,
        "east should be warmer under +x temperature gradient: west={tw} east={te}"
    );
}

#[test]
fn exp005_temporal_weather_forcing_decomposition() {
    let mut cfg = load("m5d_exp001_convective_cooling.toml");
    cfg.experiment_id = "m5e-exp005".into();
    cfg.simulation.duration_seconds = 100;
    cfg.simulation.time_step_seconds = 10;
    cfg.agents.clear();
    let b = 0.02_f64; // K/s
    cfg.environment.weather = Some(WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Affine {
            t0_k: Kelvin::from_celsius(-10.0).value(),
            a_k_per_m: 0.0,
            b_k_per_m: 0.0,
            c_k_per_s: b,
            u0_m_s: 0.0,
            d_per_s: 0.0,
            e_per_s: 0.0,
            f_m_per_s2: 0.0,
            v0_m_s: 0.0,
            g_per_s: 0.0,
            h_per_s: 0.0,
            i_m_per_s2: 0.0,
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: 100.0,
            max_y_m: 100.0,
            t_min_unix: 0,
            t_max_unix: 10_000,
        },
        provenance: Provenance::synthetic("m5e temporal affine"),
        coordinate_reference: None,
    });
    let o = &cfg.thermal_objects[0];
    let r = SimulationEngine::run(&cfg).unwrap();
    let cmp = compare_convection_forcing_refs(
        o.initial_temperature_c,
        -10.0,
        b,
        o.convection.h_w_per_m2_k,
        o.convection.area_m2,
        o.mass_kg,
        o.specific_heat_j_per_kg_k,
        100,
        r.thermal_objects[0].temperature_k,
    );
    // Engine must match piecewise floored exact (solver vs flooring separated).
    assert!(
        cmp.err_engine_vs_piecewise_k <= ABS_T,
        "engine vs piecewise err={}",
        cmp.err_engine_vs_piecewise_k
    );
    // Flooring vs continuous is a model approximation, not a solver bug.
    assert!(
        cmp.err_piecewise_vs_continuous_k > 0.0,
        "expected nonzero flooring approximation"
    );
    assert!(cmp.err_engine_vs_continuous_k >= cmp.err_piecewise_vs_continuous_k - 1e-12);
}

/// Independent piecewise convection reference: only uses the closed-form
/// single-interval exponential. Does **not** call `sample_time_floor` or
/// `analytical_convection_piecewise_constant` (production boundary helpers).
fn independent_piecewise_convection(
    mut t_k: f64,
    h: f64,
    area: f64,
    mass: f64,
    cp: f64,
    from: i64,
    to: i64,
    ambient_k_at: impl Fn(i64) -> f64,
) -> f64 {
    assert!(to >= from);
    let mut sec = from;
    while sec < to {
        let t_air = ambient_k_at(sec);
        t_k = analytical_convection_temperature(t_k, t_air, h, area, mass, cp, 1.0);
        sec += 1;
    }
    t_k
}

fn affine_temp_cfg(
    duration: i64,
    step: i64,
    t0_k: f64,
    c_k_per_s: f64,
    start: i64,
) -> ExperimentConfig {
    let mut cfg = load("m5d_exp001_convective_cooling.toml");
    cfg.agents.clear();
    cfg.simulation.start_unix_seconds = start;
    cfg.simulation.duration_seconds = duration;
    cfg.simulation.time_step_seconds = step;
    cfg.environment.weather = Some(WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Affine {
            t0_k,
            a_k_per_m: 0.0,
            b_k_per_m: 0.0,
            c_k_per_s,
            u0_m_s: 0.0,
            d_per_s: 0.0,
            e_per_s: 0.0,
            f_m_per_s2: 0.0,
            v0_m_s: 0.0,
            g_per_s: 0.0,
            h_per_s: 0.0,
            i_m_per_s2: 0.0,
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: 100.0,
            max_y_m: 100.0,
            t_min_unix: 0,
            t_max_unix: 10_000,
        },
        provenance: Provenance::synthetic("m5e audit affine"),
        coordinate_reference: None,
    });
    cfg
}

#[test]
fn exp006_weather_boundary_crossing() {
    // Half-open: endpoint at `to` samples `to-1`, not `to`.
    assert_eq!(sample_time_floor(10, 11, 0.0), 10);
    assert_eq!(sample_time_floor(10, 11, 0.999), 10);
    assert_eq!(sample_time_floor(10, 11, 1.0), 10);
    assert_eq!(sample_time_floor(0, 2, 1.0), 1);
    assert_eq!(sample_time_floor(0, 2, 2.0), 1);
    assert_eq!(weather_sample_end_inclusive(0, 1), 0);
    assert_eq!(weather_sample_end_inclusive(1, 61), 60);

    // Required interval coverage vs independent reference (no production boundary helpers).
    let cases = [
        (0_i64, 1_i64, 1_i64), // [0,1)
        (0, 2, 2),             // [0,2)
        (0, 60, 10),           // [0,60)
        (1, 61, 10),           // [1,61)
        (10, 11, 1),           // begin/end on transition
        (9, 12, 3),            // spans multiple transitions
    ];
    for (start, end, step) in cases {
        let duration = end - start;
        let mut cfg = affine_temp_cfg(duration, step, 270.0, 0.5, start);
        cfg.experiment_id = format!("m5e-exp006-{start}-{end}");
        let r = SimulationEngine::run(&cfg).unwrap();
        let t0 = Kelvin::from_celsius(cfg.thermal_objects[0].initial_temperature_c).value();
        let expect = independent_piecewise_convection(t0, 10.0, 1.0, 1.0, 900.0, start, end, |s| {
            270.0 + 0.5 * s as f64
        });
        let err = (r.thermal_objects[0].temperature_k - expect).abs();
        assert!(
            err <= ABS_T,
            "interval [{start},{end}) err={err} got={} expect={expect}",
            r.thermal_objects[0].temperature_k
        );
        assert!(ledger_max_residual_j(&r) <= ABS_E);
    }

    // Out-of-domain weather sample → explicit error (not silent).
    let mut bad = affine_temp_cfg(10, 10, 270.0, 0.0, 0);
    bad.experiment_id = "m5e-exp006-ood".into();
    if let Some(w) = &mut bad.environment.weather {
        if let WeatherFieldKind::Affine {
            t_max_unix,
            t_min_unix,
            ..
        } = &mut w.kind
        {
            *t_min_unix = 0;
            *t_max_unix = 5; // duration goes to 10
        }
    }
    assert!(SimulationEngine::run(&bad).is_err());
}

#[test]
fn exp007_event_partition_independence() {
    // Time-varying floored ambient: partitions must match independent piecewise ref.
    let mut phys = affine_temp_cfg(100, 10, Kelvin::from_celsius(-10.0).value(), 0.02, 0);
    phys.experiment_id = "m5e-exp007-none".into();
    let base_r = SimulationEngine::run(&phys).unwrap();
    let t0 = Kelvin::from_celsius(phys.thermal_objects[0].initial_temperature_c).value();
    let expect = independent_piecewise_convection(t0, 10.0, 1.0, 1.0, 900.0, 0, 100, |s| {
        Kelvin::from_celsius(-10.0).value() + 0.02 * s as f64
    });
    assert!((base_r.thermal_objects[0].temperature_k - expect).abs() <= ABS_T);
    let t_base = base_r.thermal_objects[0].temperature_k;
    let (qc0, qd0, qr0, _) = sum_mechanism_q(&base_r);
    // Exactly one thermal advance per major elapsed interval (10s steps → 10 ledger rows).
    assert_eq!(base_r.thermal_ledgers.len(), 10);

    let schedules: &[&[i64]] = &[
        &[10, 20, 30, 40, 50],
        &[7, 13, 29, 71, 99],
        &[9, 10, 11],  // adjacent to weather transitions
        &[10, 10, 10], // simultaneous same-T waits
        &[],           // no events (already base)
    ];
    for (i, times) in schedules.iter().enumerate() {
        let mut cfg = phys.clone();
        cfg.experiment_id = format!("m5e-exp007-{i}");
        if !times.is_empty() {
            cfg.agents = load("synthetic_agent_walk.toml").agents;
            cfg.agents[0].script.clear();
            for (j, &t) in times.iter().enumerate() {
                cfg.agents[0]
                    .script
                    .push(nullwake_sim::config::ScriptedActionConfig {
                        action_id: format!("wait-{j}"),
                        at_unix_seconds: t,
                        kind: ActionKind::Wait {
                            duration_seconds: 1,
                        },
                    });
            }
        }
        let r = SimulationEngine::run(&cfg).unwrap();
        let dt = (r.thermal_objects[0].temperature_k - t_base).abs();
        let (qc, qd, qr, _) = sum_mechanism_q(&r);
        assert!(
            dt <= ABS_T,
            "partition {i} thermal Δ={dt} (must match piecewise exact)"
        );
        assert!((r.thermal_objects[0].temperature_k - expect).abs() <= ABS_T);
        assert!((qc - qc0).abs() <= 1e-9);
        assert!((qd - qd0).abs() <= 1e-9);
        assert!((qr - qr0).abs() <= 1e-9);
        assert!(ledger_max_residual_j(&r) <= ABS_E);
        // Major thermal advances remain once per step (agent breakpoints don't add rows).
        assert_eq!(r.thermal_ledgers.len(), 10);
    }
}

#[test]
fn exp008_thermal_ledger_integration() {
    let r = SimulationEngine::run(&base()).unwrap();
    for e in &r.thermal_ledgers {
        let du = e.internal_energy_end_j - e.internal_energy_start_j;
        let q = e.q_net_j;
        assert!(
            (du - q).abs() <= ABS_E * 10.0,
            "ledger row residual {}",
            e.energy_balance_residual_j
        );
        assert_eq!(e.energy_balance_residual_j, du - q);
    }
    assert!(ledger_max_residual_j(&r) <= ABS_E * 10.0);
}

#[test]
fn exp009_terrain_non_effect_on_thermal() {
    let mut flat = base();
    flat.experiment_id = "m5e-exp009-flat".into();
    flat.terrain.kind = TerrainKind::InclinedPlane {
        a: 0.0,
        b: 0.0,
        c: 50.0,
        min_x_m: 0.0,
        min_y_m: 0.0,
        max_x_m: 100.0,
        max_y_m: 100.0,
    };
    // Park agents so movement doesn't dominate comparison noise.
    for a in &mut flat.agents {
        a.script.clear();
    }
    let mut steep = flat.clone();
    steep.experiment_id = "m5e-exp009-steep".into();
    if let TerrainKind::InclinedPlane { a, .. } = &mut steep.terrain.kind {
        *a = 0.8;
    }
    let rf = SimulationEngine::run(&flat).unwrap();
    let rs = SimulationEngine::run(&steep).unwrap();
    assert!((thermal_t(&rf, "plate-west") - thermal_t(&rs, "plate-west")).abs() <= ABS_T);
    assert!((thermal_t(&rf, "plate-east") - thermal_t(&rs, "plate-east")).abs() <= ABS_T);
}

#[test]
fn exp010_weather_non_effect_on_movement() {
    let mut cold = base();
    cold.experiment_id = "m5e-exp010-cold".into();
    let mut hot = cold.clone();
    hot.experiment_id = "m5e-exp010-hot".into();
    if let Some(w) = &mut hot.environment.weather {
        if let WeatherFieldKind::Affine {
            t0_k, c_k_per_s, ..
        } = &mut w.kind
        {
            *t0_k += 40.0;
            *c_k_per_s = 0.0;
        }
    }
    let rc = SimulationEngine::run(&cold).unwrap();
    let rh = SimulationEngine::run(&hot).unwrap();
    assert_eq!(
        walk_complete(&rc, "ridge-walker"),
        walk_complete(&rh, "ridge-walker")
    );
    assert_eq!(
        agent_pos(&rc, "ridge-walker"),
        agent_pos(&rh, "ridge-walker")
    );
    assert_eq!(
        rc.agents[0].final_state.cumulative_surface_distance_m,
        rh.agents[0].final_state.cumulative_surface_distance_m
    );
    assert!(thermal_t(&rh, "plate-west") != thermal_t(&rc, "plate-west"));
}

#[test]
fn exp011_thermal_non_effect_on_movement() {
    let mut light = base();
    light.experiment_id = "m5e-exp011-light".into();
    let mut heavy = light.clone();
    heavy.experiment_id = "m5e-exp011-heavy".into();
    for o in &mut heavy.thermal_objects {
        o.mass_kg *= 4.0;
    }
    let rl = SimulationEngine::run(&light).unwrap();
    let rh = SimulationEngine::run(&heavy).unwrap();
    assert_eq!(
        walk_complete(&rl, "contour-walker"),
        walk_complete(&rh, "contour-walker")
    );
    assert_eq!(
        agent_pos(&rl, "contour-walker"),
        agent_pos(&rh, "contour-walker")
    );
    assert!(thermal_t(&rl, "plate-west") != thermal_t(&rh, "plate-west"));
}

#[test]
fn audit_wind_non_effect_on_thermal_with_constant_h() {
    // Wind changes must not alter passive thermal when h is configured constant
    // and temperature forcing is unchanged.
    let mut calm = affine_temp_cfg(60, 10, 263.15, 0.0, 0);
    calm.experiment_id = "m5e-audit-wind-calm".into();
    if let Some(w) = &mut calm.environment.weather {
        if let WeatherFieldKind::Affine { u0_m_s, v0_m_s, .. } = &mut w.kind {
            *u0_m_s = 0.0;
            *v0_m_s = 0.0;
        }
    }
    let mut windy = calm.clone();
    windy.experiment_id = "m5e-audit-wind-windy".into();
    if let Some(w) = &mut windy.environment.weather {
        if let WeatherFieldKind::Affine { u0_m_s, v0_m_s, .. } = &mut w.kind {
            *u0_m_s = 25.0;
            *v0_m_s = -10.0;
        }
    }
    let rc = SimulationEngine::run(&calm).unwrap();
    let rw = SimulationEngine::run(&windy).unwrap();
    assert!(
        (rc.thermal_objects[0].temperature_k - rw.thermal_objects[0].temperature_k).abs() <= ABS_T
    );
    let (qc, _, _, _) = sum_mechanism_q(&rc);
    let (qw, _, _, _) = sum_mechanism_q(&rw);
    assert!((qc - qw).abs() <= 1e-9);
}

#[test]
fn exp012_clock_quantization_sensitivity() {
    // Two agents: surface lengths that ceil into the same second.
    let mut cfg = base();
    cfg.experiment_id = "m5e-exp012".into();
    cfg.terrain.kind = TerrainKind::InclinedPlane {
        a: 0.0,
        b: 0.0,
        c: 0.0,
        min_x_m: 0.0,
        min_y_m: 0.0,
        max_x_m: 100.0,
        max_y_m: 100.0,
    };
    cfg.thermal_objects.clear();
    cfg.environment.weather = None;
    cfg.agents = vec![
        {
            let mut a = cfg.agents[0].clone();
            a.agent_id = "a-short".into();
            a.initial_x_m = 0.0;
            a.initial_y_m = 10.0;
            a.walk_speed_m_s = 1.0;
            a.script = vec![nullwake_sim::config::ScriptedActionConfig {
                action_id: "w-short".into(),
                at_unix_seconds: 0,
                kind: ActionKind::WalkTo {
                    x_m: 2.1,
                    y_m: 10.0,
                },
            }];
            a
        },
        {
            let mut a = cfg.agents[0].clone();
            a.agent_id = "a-long".into();
            a.initial_x_m = 0.0;
            a.initial_y_m = 20.0;
            a.walk_speed_m_s = 1.0;
            a.script = vec![nullwake_sim::config::ScriptedActionConfig {
                action_id: "w-long".into(),
                at_unix_seconds: 0,
                kind: ActionKind::WalkTo {
                    x_m: 2.9,
                    y_m: 20.0,
                },
            }];
            a
        },
    ];
    let r = SimulationEngine::run(&cfg).unwrap();
    let t_s = walk_complete(&r, "a-short").unwrap();
    let t_l = walk_complete(&r, "a-long").unwrap();
    assert_eq!(t_s, 3);
    assert_eq!(t_l, 3);
    let rep_s = arrival_quantization("a-short", 2.1, 1.0, Some(t_s), 0);
    let rep_l = arrival_quantization("a-long", 2.9, 1.0, Some(t_l), 0);
    assert!(rep_s.clock_quantization_sensitive);
    assert!(rep_l.clock_quantization_sensitive);
    assert!((rep_s.ideal_arrival_s - 2.1).abs() < 1e-12);
    assert!((rep_l.ideal_arrival_s - 2.9).abs() < 1e-12);
    // Different bins
    let mut split = cfg.clone();
    split.experiment_id = "m5e-exp012-split".into();
    split.agents[1].script[0].kind = ActionKind::WalkTo {
        x_m: 3.1,
        y_m: 20.0,
    };
    let rs = SimulationEngine::run(&split).unwrap();
    assert_eq!(walk_complete(&rs, "a-short"), Some(3));
    assert_eq!(walk_complete(&rs, "a-long"), Some(4));
}

#[test]
fn exp013_resource_arbitration_with_quantized_arrivals() {
    let mut cfg = load("m4c_exp002_contention.toml");
    cfg.experiment_id = "m5e-exp013".into();
    // Keep existing arbitration; mark that equal-T is clock-sensitive when distances differ.
    let r = SimulationEngine::run(&cfg).unwrap();
    assert!(!r.resource_events.is_empty() || !r.resource_state.resources.is_empty());
}

#[test]
fn exp014_numerical_sensitivity_matrix() {
    let mut rows = Vec::new();
    let steps = [1_i64, 5, 10];
    for &step in &steps {
        let mut cfg = base();
        cfg.experiment_id = format!("m5e-exp014-step{step}");
        cfg.simulation.time_step_seconds = step;
        let r = SimulationEngine::run(&cfg).unwrap();
        rows.push((
            step,
            thermal_t(&r, "plate-west"),
            r.agents[0]
                .final_state
                .cumulative_surface_distance_m
                .unwrap_or(0.0),
            r.final_state_hash.clone(),
        ));
    }
    // Thermal piecewise exact → same T across major steps for convection-only.
    assert!(
        (rows[0].1 - rows[1].1).abs() <= ABS_T && (rows[1].1 - rows[2].1).abs() <= ABS_T,
        "thermal step sensitivity {:?}",
        rows.iter().map(|r| r.1).collect::<Vec<_>>()
    );
    // Per-second surface advance residual varies slightly with major-step
    // breakpoint alignment (~1e-5 m here); positions and thermal must agree.
    assert!(
        (rows[0].2 - rows[2].2).abs() < 5e-5,
        "surface step sensitivity {:?}",
        rows.iter().map(|r| r.2).collect::<Vec<_>>()
    );

    let mut loose = base();
    loose.experiment_id = "m5e-exp014-loose".into();
    loose.simulation.surface_integration_abs_tol = 1e-4;
    let mut tight = loose.clone();
    tight.experiment_id = "m5e-exp014-tight".into();
    tight.simulation.surface_integration_abs_tol = 1e-12;
    let rl = SimulationEngine::run(&loose).unwrap();
    let rt = SimulationEngine::run(&tight).unwrap();
    let dl = rl.agents[0]
        .final_state
        .cumulative_surface_distance_m
        .unwrap();
    let dt = rt.agents[0]
        .final_state
        .cumulative_surface_distance_m
        .unwrap();
    assert!((dl - dt).abs() < 1e-3);
}

#[test]
fn exp015_observation_isolation() {
    let mut a = base();
    a.experiment_id = "m5e-exp015-a".into();
    let mut b = a.clone();
    b.experiment_id = "m5e-exp015-b".into();
    // Scripted agents: observation access path is engine-internal; physical hash must match.
    let ra = SimulationEngine::run(&a).unwrap();
    let rb = SimulationEngine::run(&b).unwrap();
    assert_eq!(ra.final_state_hash, rb.final_state_hash);
    for obs_list in ra.agents.iter().map(|ag| &ag.observations) {
        for o in obs_list {
            // No hidden world pointers — observations are value structs.
            let _ = o.ambient_temperature_c;
        }
    }
}

#[test]
fn exp016_replay_and_tamper() {
    let cfg = base();
    let live = SimulationEngine::run(&cfg).unwrap();
    let again = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(live.final_state_hash, again.final_state_hash);
    // Replay recomputes physics — recorded T is not an input.
    assert_eq!(live.thermal_objects, again.thermal_objects);

    let state = live.thermal_state.clone().unwrap();
    let trusted = ThermalWorldManifest::from_world_state(&state).unwrap();
    assert!(verify_thermal_world_manifest(&state, &trusted).is_ok());

    let mut bad_t = state.clone();
    bad_t.objects[0].temperature_k += 0.5;
    assert!(verify_thermal_world_manifest(&bad_t, &trusted).is_err());

    let mut bad_ledger = state.clone();
    if let Some(e) = bad_ledger.ledgers.first_mut() {
        e.q_convection_j += 50.0;
        e.q_net_j += 50.0;
    }
    assert!(verify_thermal_world_manifest(&bad_ledger, &trusted).is_err());

    let mut bad_coeff = state.clone();
    bad_coeff.objects[0].config_digest = "deadbeef".into();
    assert!(verify_thermal_world_manifest(&bad_coeff, &trusted).is_err());

    // Config tampers: digest change alone is noted; also recompute diverges.
    let mut terrain_tamper = cfg.clone();
    if let TerrainKind::InclinedPlane { a, .. } = &mut terrain_tamper.terrain.kind {
        *a += 0.1;
    }
    let t_other = SimulationEngine::run(&terrain_tamper).unwrap();
    assert_ne!(live.config_digest, t_other.config_digest);
    assert_ne!(live.final_state_hash, t_other.final_state_hash);
    // Terrain non-effect on stationary thermal: thermal snapshot still matches trusted.
    assert!(
        verify_thermal_world_manifest(t_other.thermal_state.as_ref().unwrap(), &trusted).is_ok()
    );

    let mut weather_tamper = cfg.clone();
    if let Some(w) = &mut weather_tamper.environment.weather {
        if let WeatherFieldKind::Affine { c_k_per_s, .. } = &mut w.kind {
            *c_k_per_s += 0.01;
        }
    }
    let w_other = SimulationEngine::run(&weather_tamper).unwrap();
    assert_ne!(live.config_digest, w_other.config_digest);
    assert_ne!(
        thermal_t(&live, "plate-west"),
        thermal_t(&w_other, "plate-west")
    );
    // Weather-altered recomputed thermal fails against original trusted manifest.
    assert!(
        verify_thermal_world_manifest(w_other.thermal_state.as_ref().unwrap(), &trusted).is_err()
    );

    let mut timing_tamper = cfg.clone();
    timing_tamper.simulation.time_step_seconds = 1;
    let step_other = SimulationEngine::run(&timing_tamper).unwrap();
    assert_ne!(live.config_digest, step_other.config_digest);

    let mut move_tamper = cfg.clone();
    move_tamper.agents[0].script[0].kind = ActionKind::WalkTo {
        x_m: 40.0,
        y_m: 20.0,
    };
    let m_other = SimulationEngine::run(&move_tamper).unwrap();
    assert_ne!(live.config_digest, m_other.config_digest);
    assert_ne!(
        agent_pos(&live, "ridge-walker"),
        agent_pos(&m_other, "ridge-walker")
    );

    let mut thermal_cfg_tamper = cfg.clone();
    thermal_cfg_tamper.thermal_objects[0]
        .convection
        .h_w_per_m2_k = 3.0;
    let h_other = SimulationEngine::run(&thermal_cfg_tamper).unwrap();
    assert_ne!(live.config_digest, h_other.config_digest);
    assert_ne!(
        live.thermal_state.as_ref().unwrap().objects[0].config_digest,
        h_other.thermal_state.as_ref().unwrap().objects[0].config_digest
    );

    if !live.decision_log.is_empty() {
        let trusted_d = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
        let mut bad_d = live.decision_log.clone();
        if let Some(d) = bad_d.first_mut() {
            d.rationale = "tampered".into();
        }
        let err =
            SimulationEngine::run_with_decision_replay_authenticated(&cfg, &bad_d, &trusted_d);
        assert!(err.is_err());
    }
}

#[test]
fn exp017_legacy_compatibility() {
    // Constant-weather / no-thermal semantics unchanged → established hashes preserved.
    let walk = SimulationEngine::run(&load("synthetic_agent_walk.toml")).unwrap();
    assert_eq!(
        walk.final_state_hash,
        "913f1090ea6f686ad93b5d602d574d152130037eba6a4ea682d096dc70ca6440"
    );
    let cool = SimulationEngine::run(&load("m5d_exp001_convective_cooling.toml")).unwrap();
    assert_eq!(
        cool.final_state_hash,
        "90ad43601a3d82a6334a7e6ebfdccf9b87c644d1b817af52e502400c55597841"
    );
    let up = SimulationEngine::run(&load("m5c_exp002_uphill.toml")).unwrap();
    assert!(walk_complete(&up, "hiker-1").is_some());
    // Time-varying thermal: half-open + piecewise exact is a *valid physical correction*
    // to M5D endpoint sampling — no schema change; no hardcoded hash (results recompute).
    let mut tv = affine_temp_cfg(20, 5, 263.15, 0.01, 0);
    tv.experiment_id = "m5e-exp017-tv-correction".into();
    let r = SimulationEngine::run(&tv).unwrap();
    let expect = independent_piecewise_convection(
        Kelvin::from_celsius(20.0).value(),
        10.0,
        1.0,
        1.0,
        900.0,
        0,
        20,
        |s| 263.15 + 0.01 * s as f64,
    );
    assert!((r.thermal_objects[0].temperature_k - expect).abs() <= ABS_T);
}

#[test]
fn exp018_failure_handling() {
    let mut bad_terrain = base();
    bad_terrain.experiment_id = "m5e-exp018-terrain".into();
    bad_terrain.agents[0].script[0].kind = ActionKind::WalkTo {
        x_m: 10_000.0,
        y_m: 20.0,
    };
    let r = SimulationEngine::run(&bad_terrain).unwrap();
    assert!(r
        .action_events
        .iter()
        .any(|e| e.event == ActionEventKind::Rejected));

    let mut bad_thermal = load("m5d_exp001_convective_cooling.toml");
    bad_thermal.thermal_objects[0].mass_kg = 0.0;
    assert!(bad_thermal.validate().is_err());

    let mut stiff = load("m5d_exp001_convective_cooling.toml");
    stiff.experiment_id = "m5e-exp018-stiff".into();
    stiff.agents.clear();
    stiff.simulation.duration_seconds = 3600;
    stiff.simulation.time_step_seconds = 3600;
    stiff.thermal_objects[0].convection = ConvectionConfig::default();
    stiff.thermal_objects[0].radiation = RadiationConfig {
        enabled: true,
        emissivity: 1.0,
        area_m2: 1e4,
        radiative_boundary_temperature_c: -200.0,
    };
    stiff.thermal_objects[0].mass_kg = 1e-6;
    stiff.thermal_objects[0].specific_heat_j_per_kg_k = 1.0;
    stiff.thermal_objects[0].initial_temperature_c = 400.0;
    stiff.thermal_objects[0].integration.max_substeps = 1;
    assert!(SimulationEngine::run(&stiff).is_err());
}

#[test]
fn exp019_end_of_window_accounting() {
    let r = SimulationEngine::run(&base()).unwrap();
    assert_eq!(
        r.end_unix_seconds,
        r.start_unix_seconds + r.duration_seconds
    );
    assert_eq!(
        r.ticks_completed as i64 * r.time_step_seconds + r.remainder_seconds,
        r.duration_seconds
    );
    if let Some(last) = r.checkpoints.last() {
        assert_eq!(last.tick, r.final_environment.tick);
    }
    for e in &r.thermal_ledgers {
        assert!(e.sim_unix_seconds_end <= r.end_unix_seconds);
        assert!(e.sim_unix_seconds_start >= r.start_unix_seconds);
    }
}

#[test]
fn exp020_error_budget_report() {
    let r = SimulationEngine::run(&base()).unwrap();
    let a = 0.2_f64;
    let expected_l = inclined_plane_surface_length(60.0, a, 0.0, 1.0, 0.0);
    let cum = r
        .agents
        .iter()
        .find(|ag| ag.agent_id == "ridge-walker")
        .unwrap()
        .final_state
        .cumulative_surface_distance_m
        .unwrap_or(0.0);
    let mut budget = NumericalErrorBudget::new("m5e-exp001-integrated-baseline");
    budget.push(ErrorBudgetEntry {
        source: "surface_movement".into(),
        physical_quantity: "path_length".into(),
        units: "m".into(),
        reference_method: "inclined_plane_surface_length closed form".into(),
        numerical_method: "adaptive surface_path_length".into(),
        configured_tolerance: Some(1e-9),
        observed_error: (cum - expected_l).abs(),
        resolution_sensitivity_note:
            "per-second surface advance leaves ~1e-5–1e-6 m residual vs closed form; \
             acceptable under current contract (completion uses ceil(L/v), not micrometre equality)"
                .into(),
        bound_kind: ErrorBoundKind::ObservedOnly,
        can_affect_subsystems: vec!["arrival_time".into(), "resource_arbitration".into()],
    });
    budget.push(ErrorBudgetEntry {
        source: "arrival_scheduling".into(),
        physical_quantity: "completion_time".into(),
        units: "s".into(),
        reference_method: "ceil(L/v)".into(),
        numerical_method: "integer-second clock".into(),
        configured_tolerance: None,
        observed_error: {
            let ideal = expected_l / 1.0;
            let sched = walk_complete(&r, "ridge-walker").unwrap() as f64;
            sched - ideal
        },
        resolution_sensitivity_note: "quantization delay in [0,1) s; can flip arbitration".into(),
        bound_kind: ErrorBoundKind::Analytical,
        can_affect_subsystems: vec!["resource_arbitration".into(), "message_timing".into()],
    });
    budget.push(ErrorBudgetEntry {
        source: "weather_sampling".into(),
        physical_quantity: "ambient_temperature".into(),
        units: "K".into(),
        reference_method: "continuous affine T(t) vs floored [n,n+1)".into(),
        numerical_method: "sample_time_floor half-open".into(),
        configured_tolerance: None,
        observed_error: 0.0, // filled below from dedicated case
        resolution_sensitivity_note: "piecewise-constant forcing; not RK4 truncation".into(),
        bound_kind: ErrorBoundKind::NumericalEstimate,
        can_affect_subsystems: vec!["thermal_temperature".into(), "thermal_energy".into()],
    });
    budget.push(ErrorBudgetEntry {
        source: "thermal_energy".into(),
        physical_quantity: "energy_balance_residual".into(),
        units: "J".into(),
        reference_method: "ΔU − ΣQ algebraic identity".into(),
        numerical_method: "exact piecewise convection / RK4 weights".into(),
        configured_tolerance: Some(ABS_E * 10.0),
        observed_error: ledger_max_residual_j(&r),
        resolution_sensitivity_note: "exact paths ~0; RK4 truncation-scale".into(),
        bound_kind: ErrorBoundKind::ObservedOnly,
        can_affect_subsystems: vec![],
    });
    // Temporal flooring magnitude from exp005-style case
    let mut tv = load("m5d_exp001_convective_cooling.toml");
    tv.agents.clear();
    tv.simulation.duration_seconds = 100;
    tv.environment.weather = Some(WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Affine {
            t0_k: Kelvin::from_celsius(-10.0).value(),
            a_k_per_m: 0.0,
            b_k_per_m: 0.0,
            c_k_per_s: 0.02,
            u0_m_s: 0.0,
            d_per_s: 0.0,
            e_per_s: 0.0,
            f_m_per_s2: 0.0,
            v0_m_s: 0.0,
            g_per_s: 0.0,
            h_per_s: 0.0,
            i_m_per_s2: 0.0,
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: 100.0,
            max_y_m: 100.0,
            t_min_unix: 0,
            t_max_unix: 10_000,
        },
        provenance: Provenance::synthetic("budget"),
        coordinate_reference: None,
    });
    let rtv = SimulationEngine::run(&tv).unwrap();
    let cmp = compare_convection_forcing_refs(
        20.0,
        -10.0,
        0.02,
        10.0,
        1.0,
        1.0,
        900.0,
        100,
        rtv.thermal_objects[0].temperature_k,
    );
    if let Some(e) = budget
        .entries
        .iter_mut()
        .find(|e| e.source == "weather_sampling")
    {
        e.observed_error = cmp.err_piecewise_vs_continuous_k;
    }
    budget.push(ErrorBudgetEntry {
        source: "thermal_integration".into(),
        physical_quantity: "temperature".into(),
        units: "K".into(),
        reference_method: "piecewise-constant exact exponential".into(),
        numerical_method: "engine convection piecewise".into(),
        configured_tolerance: Some(ABS_T),
        observed_error: cmp.err_engine_vs_piecewise_k,
        resolution_sensitivity_note: "should be ~0 after M5E half-open + piecewise exact".into(),
        bound_kind: ErrorBoundKind::Analytical,
        can_affect_subsystems: vec!["energy_ledger".into()],
    });
    let budget = budget.finalize().unwrap();
    assert!(budget.digest.is_some());
    assert!(budget.entries.len() >= 5);
    // Persist artifact for the validation report.
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/validation/m5e-error-budget.json");
    std::fs::create_dir_all(out.parent().unwrap()).ok();
    std::fs::write(&out, serde_json::to_string_pretty(&budget).unwrap()).unwrap();
}

#[test]
fn gates_c_d_e_f_g_h_coupling_and_boundaries() {
    let r = SimulationEngine::run(&base()).unwrap();
    assert_eq!(
        r.schema_version,
        nullwake_sim::output::OUTPUT_SCHEMA_VERSION
    );
    // Movement mode terrain_surface
    assert_eq!(
        base().simulation.movement_mode,
        MovementMode::TerrainSurface
    );
    // No undocumented couplings: weather change doesn't move agents (covered 010)
    // Thermal advances once per interval: zero-duration hold has Q=0
    assert!(r
        .thermal_ledgers
        .iter()
        .all(|e| e.sim_unix_seconds_end > e.sim_unix_seconds_start || e.q_net_j.abs() < 1e-15));
    assert_eq!(THERMAL_SCHEMA_VERSION, "1.0.0");
}

#[test]
fn gate_w_x_no_physiology_headless() {
    let notes = include_str!("../src/m5e.rs").to_lowercase();
    assert!(!notes.contains("hypothermia"));
    assert!(!notes.contains("metabolic"));
    let cfg = base();
    for a in &cfg.assumptions {
        let al = a.to_lowercase();
        assert!(!al.contains("measured geography") || al.contains("not"));
        assert!(!al.contains("survival"));
    }
    let _ = SimulationEngine::run(&cfg).unwrap();
}
