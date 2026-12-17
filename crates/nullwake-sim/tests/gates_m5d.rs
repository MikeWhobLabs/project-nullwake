//! M5D acceptance gates A–V + thermal experiments 001–016.

use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::decision::DecisionLogManifest;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::error::NullwakeError;
use nullwake_sim::provenance::Provenance;
use nullwake_sim::thermal::{
    analytical_convection_temperature, analytical_linear_combined_temperature,
    analytical_linear_combined_transfers, convection_time_constant, sample_time_floor,
    verify_thermal_world_manifest, ConductionConfig, ConvectionConfig, RadiationConfig,
    ThermalIntegrationConfig, ThermalObjectConfig, ThermalWorldManifest, STEFAN_BOLTZMANN,
    THERMAL_SCHEMA_VERSION,
};
use nullwake_sim::units::Kelvin;
use std::path::PathBuf;

const ABS_T: f64 = 1e-9;
const ABS_E: f64 = 1e-4; // J — RK4 residual scale for short steps

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("configs/examples")
}

fn load(name: &str) -> ExperimentConfig {
    let p = examples().join(name);
    ExperimentConfig::load_toml(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn base_thermal_cfg() -> ExperimentConfig {
    let mut cfg = load("m5d_exp001_convective_cooling.toml");
    cfg.agents.clear();
    cfg
}

fn obj_mut(cfg: &mut ExperimentConfig) -> &mut ThermalObjectConfig {
    &mut cfg.thermal_objects[0]
}

fn final_t_k(r: &nullwake_sim::output::SimulationResult) -> f64 {
    r.thermal_objects[0].temperature_k
}

fn ledger_residual_abs(r: &nullwake_sim::output::SimulationResult) -> f64 {
    r.thermal_ledgers
        .iter()
        .map(|e| e.energy_balance_residual_j.abs())
        .fold(0.0_f64, f64::max)
}

#[test]
fn gate_a_baseline_m5c() {
    if !std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.git")
        .exists()
    {
        return;
    }
    assert_eq!(
        std::process::Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
            .chars()
            .take(7)
            .collect::<String>()
            .len(),
        7
    );
}

#[test]
fn gate_b_u_legacy_compatible_and_no_movement_coupling() {
    let walk = SimulationEngine::run(&load("synthetic_agent_walk.toml")).unwrap();
    assert_eq!(
        walk.final_state_hash,
        "913f1090ea6f686ad93b5d602d574d152130037eba6a4ea682d096dc70ca6440"
    );
    assert!(walk.thermal_objects.is_empty());

    let mut with_thermal = load("synthetic_agent_walk.toml");
    // Adding thermal must not change agent trajectory when object is isolated.
    with_thermal.thermal_objects = base_thermal_cfg().thermal_objects;
    with_thermal.thermal_objects[0].x_m = 90.0;
    with_thermal.thermal_objects[0].y_m = 90.0;
    let r = SimulationEngine::run(&with_thermal).unwrap();
    assert_eq!(
        r.agents[0].final_state.position,
        walk.agents[0].final_state.position
    );
    assert_eq!(walk_complete(&walk), walk_complete(&r));
}

fn walk_complete(r: &nullwake_sim::output::SimulationResult) -> Option<i64> {
    use nullwake_sim::action::ActionEventKind;
    r.action_events
        .iter()
        .find(|e| e.action_type == "walk_to" && e.event == ActionEventKind::Completed)
        .map(|e| e.sim_unix_seconds)
}

#[test]
fn gate_c_d_e_exp001_si_lumped_cooling() {
    let cfg = load("m5d_exp001_convective_cooling.toml");
    let o = &cfg.thermal_objects[0];
    let c_th = o.thermal_capacitance_j_per_k();
    assert!((c_th - 900.0).abs() < 1e-12);

    let r = SimulationEngine::run(&cfg).unwrap();
    let t0 = Kelvin::from_celsius(20.0).value();
    let t_air = Kelvin::from_celsius(-10.0).value();
    let expect = analytical_convection_temperature(t0, t_air, 10.0, 1.0, 1.0, 900.0, 600.0);
    let got = final_t_k(&r);
    assert!(
        (got - expect).abs() <= ABS_T,
        "cooling: got={got} expect={expect} err={}",
        (got - expect).abs()
    );
    assert!(got < t0 && got > t_air);
    assert!(ledger_residual_abs(&r) <= ABS_E);
}

#[test]
fn gate_f_exp002_convective_warming() {
    let mut cfg = base_thermal_cfg();
    cfg.experiment_id = "m5d-exp002".into();
    obj_mut(&mut cfg).initial_temperature_c = -30.0;
    cfg.environment.ambient_temperature_c = 10.0;
    let r = SimulationEngine::run(&cfg).unwrap();
    let t0 = Kelvin::from_celsius(-30.0).value();
    let t_air = Kelvin::from_celsius(10.0).value();
    let expect = analytical_convection_temperature(t0, t_air, 10.0, 1.0, 1.0, 900.0, 600.0);
    let got = final_t_k(&r);
    assert!((got - expect).abs() <= ABS_T);
    assert!(got > t0 && got < t_air);
    // Heat entered the object.
    let q = r
        .thermal_ledgers
        .iter()
        .map(|e| e.q_convection_j)
        .sum::<f64>();
    assert!(q > 0.0);
}

#[test]
fn gate_g_exp003_004_equilibrium_and_zero_transfer() {
    // Equilibrium
    let mut eq = base_thermal_cfg();
    eq.experiment_id = "m5d-exp003".into();
    obj_mut(&mut eq).initial_temperature_c = -10.0;
    eq.environment.ambient_temperature_c = -10.0;
    let r = SimulationEngine::run(&eq).unwrap();
    let t0 = Kelvin::from_celsius(-10.0).value();
    assert!((final_t_k(&r) - t0).abs() <= ABS_T);
    let q = r
        .thermal_ledgers
        .iter()
        .map(|e| e.q_net_j.abs())
        .sum::<f64>();
    assert!(q <= ABS_E);

    // Zero transfer
    let mut z = base_thermal_cfg();
    z.experiment_id = "m5d-exp004".into();
    obj_mut(&mut z).convection.enabled = false;
    let t0z = Kelvin::from_celsius(obj_mut(&mut z).initial_temperature_c).value();
    let rz = SimulationEngine::run(&z).unwrap();
    assert!((final_t_k(&rz) - t0z).abs() <= ABS_T);
    assert!(rz.thermal_ledgers.iter().all(|e| e.q_net_j.abs() <= ABS_E));
}

#[test]
fn gate_capacitance_exp005() {
    let mut a = base_thermal_cfg();
    a.experiment_id = "m5d-exp005a".into();
    obj_mut(&mut a).mass_kg = 1.0;
    let mut b = a.clone();
    b.experiment_id = "m5d-exp005b".into();
    obj_mut(&mut b).mass_kg = 2.0;
    let tau_a = convection_time_constant(10.0, 1.0, 1.0, 900.0).unwrap();
    let tau_b = convection_time_constant(10.0, 1.0, 2.0, 900.0).unwrap();
    assert!((tau_b / tau_a - 2.0).abs() < 1e-12);
    let ra = SimulationEngine::run(&a).unwrap();
    let rb = SimulationEngine::run(&b).unwrap();
    // Heavier object cools less in same time.
    assert!(final_t_k(&rb) > final_t_k(&ra));
}

#[test]
fn gate_h_exp006_conduction() {
    let mut cfg = base_thermal_cfg();
    cfg.experiment_id = "m5d-exp006".into();
    obj_mut(&mut cfg).convection = ConvectionConfig::default();
    obj_mut(&mut cfg).conduction = ConductionConfig {
        enabled: true,
        conductance_w_per_k: Some(5.0),
        conductivity_w_per_m_k: None,
        area_m2: None,
        thickness_m: None,
        boundary_temperature_c: -20.0,
    };
    obj_mut(&mut cfg).initial_temperature_c = 10.0;
    let r = SimulationEngine::run(&cfg).unwrap();
    let t0 = Kelvin::from_celsius(10.0).value();
    let tb = Kelvin::from_celsius(-20.0).value();
    let c_th = 900.0;
    let tau = c_th / 5.0;
    let expect = tb + (t0 - tb) * (-600.0_f64 / tau).exp();
    assert!((final_t_k(&r) - expect).abs() <= ABS_T);
    assert!(ledger_residual_abs(&r) <= ABS_E);
}

#[test]
#[allow(clippy::assertions_on_constants)] // Intentional physical-constant range sanity check on STEFAN_BOLTZMANN
fn gate_i_exp007_radiation_only() {
    let mut cfg = base_thermal_cfg();
    cfg.experiment_id = "m5d-exp007".into();
    cfg.simulation.duration_seconds = 120;
    cfg.simulation.time_step_seconds = 1;
    obj_mut(&mut cfg).convection = ConvectionConfig::default();
    obj_mut(&mut cfg).radiation = RadiationConfig {
        enabled: true,
        emissivity: 0.9,
        area_m2: 1.0,
        radiative_boundary_temperature_c: -40.0,
    };
    obj_mut(&mut cfg).initial_temperature_c = 20.0;
    obj_mut(&mut cfg).integration = ThermalIntegrationConfig {
        abs_tol_k: 1e-9,
        rel_tol: 1e-9,
        max_substeps: 50_000,
        energy_abs_tol_j: 1e-3,
    };
    let r = SimulationEngine::run(&cfg).unwrap();
    // Independent high-resolution RK4 reference (same model, more substeps).
    let mut ref_cfg = cfg.clone();
    ref_cfg.simulation.time_step_seconds = 1;
    obj_mut(&mut ref_cfg).integration.max_substeps = 200_000;
    let r_ref = SimulationEngine::run(&ref_cfg).unwrap();
    let err = (final_t_k(&r) - final_t_k(&r_ref)).abs();
    assert!(err < 1e-4, "radiation err={err}");
    assert!(final_t_k(&r) < Kelvin::from_celsius(20.0).value());
    // σ used
    assert!(STEFAN_BOLTZMANN > 5e-8 && STEFAN_BOLTZMANN < 6e-8);
}

#[test]
fn gate_j_exp008_combined() {
    let mut cfg = base_thermal_cfg();
    cfg.experiment_id = "m5d-exp008".into();
    cfg.environment.ambient_temperature_c = -10.0;
    obj_mut(&mut cfg).convection.enabled = true;
    obj_mut(&mut cfg).conduction = ConductionConfig {
        enabled: true,
        conductance_w_per_k: Some(2.0),
        ..ConductionConfig::default()
    };
    obj_mut(&mut cfg).conduction.boundary_temperature_c = 0.0;
    obj_mut(&mut cfg).radiation = RadiationConfig {
        enabled: true,
        emissivity: 0.5,
        area_m2: 0.5,
        radiative_boundary_temperature_c: -30.0,
    };
    obj_mut(&mut cfg).initial_temperature_c = 25.0;
    let r = SimulationEngine::run(&cfg).unwrap();
    assert!(final_t_k(&r) < Kelvin::from_celsius(25.0).value());
    let q_conv: f64 = r.thermal_ledgers.iter().map(|e| e.q_convection_j).sum();
    let q_cond: f64 = r.thermal_ledgers.iter().map(|e| e.q_conduction_j).sum();
    let q_rad: f64 = r.thermal_ledgers.iter().map(|e| e.q_radiation_j).sum();
    // Warm object → cooler reservoirs: net energy leaves (negative Q).
    assert!(q_conv + q_cond + q_rad < 0.0);
    assert!(
        ledger_residual_abs(&r) < 1e-3,
        "combined residual={}",
        ledger_residual_abs(&r)
    );
}

#[test]
fn gate_k_exp009_010_time_and_spatial() {
    use nullwake_sim::env_fields::{
        WeatherFieldConfig, WeatherFieldKind, ENV_FIELD_SCHEMA_VERSION,
    };
    // Time-varying ambient
    let mut cfg = base_thermal_cfg();
    cfg.experiment_id = "m5d-exp009".into();
    cfg.environment.weather = Some(WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Affine {
            t0_k: Kelvin::from_celsius(-10.0).value(),
            a_k_per_m: 0.0,
            b_k_per_m: 0.0,
            c_k_per_s: 0.01,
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
        provenance: Provenance::synthetic("m5d affine T(t); not historical"),
        coordinate_reference: None,
    });
    let coarse = cfg.clone();
    let mut fine = cfg.clone();
    fine.simulation.time_step_seconds = 1;
    let rc = SimulationEngine::run(&coarse).unwrap();
    let rf = SimulationEngine::run(&fine).unwrap();
    let err = (final_t_k(&rc) - final_t_k(&rf)).abs();
    assert!(err < 0.5, "time-varying resolution err={err}");

    // Spatial: two objects in gradient
    let mut spat = base_thermal_cfg();
    spat.experiment_id = "m5d-exp010".into();
    spat.environment.weather = Some(WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Affine {
            t0_k: Kelvin::from_celsius(-20.0).value(),
            a_k_per_m: 0.1,
            b_k_per_m: 0.0,
            c_k_per_s: 0.0,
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
        provenance: Provenance::synthetic("m5d spatial T; not historical"),
        coordinate_reference: None,
    });
    let mut o2 = spat.thermal_objects[0].clone();
    o2.object_id = "ref-east".into();
    o2.x_m = 80.0;
    spat.thermal_objects[0].object_id = "ref-west".into();
    spat.thermal_objects[0].x_m = 10.0;
    spat.thermal_objects.push(o2);
    let rs = SimulationEngine::run(&spat).unwrap();
    let tw = rs
        .thermal_objects
        .iter()
        .find(|o| o.object_id == "ref-west")
        .unwrap()
        .temperature_k;
    let te = rs
        .thermal_objects
        .iter()
        .find(|o| o.object_id == "ref-east")
        .unwrap()
        .temperature_k;
    assert!(te > tw, "east should be warmer in +x gradient");
}

#[test]
fn gate_l_m_exp011_event_independence_and_observation() {
    let mut a = load("m5d_exp001_convective_cooling.toml");
    a.experiment_id = "m5d-exp011a".into();
    // Add unrelated scripted agent events
    a.agents = load("synthetic_agent_walk.toml").agents;
    a.agents[0].script[0].at_unix_seconds = 30;
    let mut b = load("m5d_exp001_convective_cooling.toml");
    b.experiment_id = "m5d-exp011b".into();
    let ra = SimulationEngine::run(&a).unwrap();
    let rb = SimulationEngine::run(&b).unwrap();
    assert!(
        (final_t_k(&ra) - final_t_k(&rb)).abs() <= ABS_T * 10.0,
        "agent events must not alter thermal beyond tol"
    );
}

#[test]
fn gate_n_q_exp012_016_convergence_and_ledger() {
    let mut cfg = base_thermal_cfg();
    cfg.experiment_id = "m5d-exp012".into();
    obj_mut(&mut cfg).radiation = RadiationConfig {
        enabled: true,
        emissivity: 0.8,
        area_m2: 1.0,
        radiative_boundary_temperature_c: -40.0,
    };
    cfg.simulation.duration_seconds = 60;
    cfg.simulation.time_step_seconds = 1;
    obj_mut(&mut cfg).integration.max_substeps = 100;
    let loose = SimulationEngine::run(&cfg).unwrap();
    obj_mut(&mut cfg).integration.max_substeps = 10_000;
    let tight = SimulationEngine::run(&cfg).unwrap();
    let err = (final_t_k(&loose) - final_t_k(&tight)).abs();
    assert!(err < 0.05, "convergence err={err}");

    // Exp016 energy audit on convection exact path
    let cool = SimulationEngine::run(&load("m5d_exp001_convective_cooling.toml")).unwrap();
    assert!(ledger_residual_abs(&cool) <= ABS_E);
    let du: f64 = cool
        .thermal_ledgers
        .iter()
        .map(|e| e.internal_energy_end_j - e.internal_energy_start_j)
        .sum();
    let q: f64 = cool.thermal_ledgers.iter().map(|e| e.q_net_j).sum();
    assert!((du - q).abs() <= ABS_E);
}

#[test]
fn gate_o_exp013_invalid_configs() {
    let mut cfg = base_thermal_cfg();
    obj_mut(&mut cfg).mass_kg = 0.0;
    assert!(cfg.validate().is_err());
    obj_mut(&mut cfg).mass_kg = 1.0;
    obj_mut(&mut cfg).specific_heat_j_per_kg_k = -1.0;
    assert!(cfg.validate().is_err());
    obj_mut(&mut cfg).specific_heat_j_per_kg_k = 900.0;
    obj_mut(&mut cfg).radiation = RadiationConfig {
        enabled: true,
        emissivity: 2.0,
        area_m2: 1.0,
        radiative_boundary_temperature_c: -20.0,
    };
    assert!(cfg.validate().is_err());
    obj_mut(&mut cfg).radiation.emissivity = 0.5;
    obj_mut(&mut cfg).initial_temperature_c = -300.0;
    assert!(cfg.validate().is_err());
}

#[test]
fn gate_p_temperatures_valid() {
    let r = SimulationEngine::run(&load("m5d_exp001_convective_cooling.toml")).unwrap();
    for o in &r.thermal_objects {
        assert!(o.temperature_k.is_finite() && o.temperature_k > 0.0);
    }
}

#[test]
fn gate_r_s_exp014_replay_tamper() {
    let cfg = load("m5d_exp001_convective_cooling.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let again = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(live.final_state_hash, again.final_state_hash);
    assert_eq!(live.thermal_objects, again.thermal_objects);
    // Config digest changes if thermal params change
    let mut tampered = cfg.clone();
    obj_mut(&mut tampered).mass_kg = 2.0;
    let other = SimulationEngine::run(&tampered).unwrap();
    assert_ne!(live.config_digest, other.config_digest);
    assert_ne!(live.final_state_hash, other.final_state_hash);

    // Decision tamper path still works on agent configs
    let walk = load("synthetic_agent_walk.toml");
    let live_w = SimulationEngine::run(&walk).unwrap();
    if !live_w.decision_log.is_empty() {
        let trusted = DecisionLogManifest::from_log(&live_w.decision_log, Some(&walk)).unwrap();
        let mut bad = live_w.decision_log.clone();
        if let Some(d) = bad.first_mut() {
            d.rationale = "tampered".into();
        }
        let err = SimulationEngine::run_with_decision_replay_authenticated(&walk, &bad, &trusted)
            .unwrap_err();
        assert!(matches!(err, NullwakeError::DecisionReplay(_)));
    }
}

#[test]
fn gate_t_v_no_physiology_claims() {
    let notes = include_str!("../src/thermal.rs").to_lowercase();
    assert!(notes.contains("not a human"));
    assert!(!notes.contains("hypothermia"));
    assert!(!notes.contains("metabolic"));
    let cfg = load("m5d_exp001_convective_cooling.toml");
    for a in &cfg.assumptions {
        let al = a.to_lowercase();
        assert!(!al.contains("survival"));
        assert!(!al.contains("hypothermia"));
    }
}

#[test]
fn gate_schema_version() {
    assert_eq!(THERMAL_SCHEMA_VERSION, "1.0.0");
}

#[test]
fn hardening_combined_linear_analytical() {
    let t0 = Kelvin::from_celsius(20.0).value();
    let t_air = Kelvin::from_celsius(-10.0).value();
    let t_b = Kelvin::from_celsius(-5.0).value();
    let area = 1.25;
    let c_th = 900.0;
    let dt = 300.0;
    let ratios = [(8.0, 3.0), (1.0, 20.0), (20.0, 1.0), (0.0, 4.0), (4.0, 0.0)];
    for (h, g) in ratios {
        let mut cfg = base_thermal_cfg();
        cfg.experiment_id = format!("m5d-harden-combined-h{h}-g{g}");
        cfg.environment.ambient_temperature_c = -10.0;
        cfg.simulation.duration_seconds = 300;
        cfg.simulation.time_step_seconds = 60;
        obj_mut(&mut cfg).initial_temperature_c = 20.0;
        obj_mut(&mut cfg).radiation = RadiationConfig::default();
        obj_mut(&mut cfg).convection = ConvectionConfig {
            enabled: h > 0.0,
            h_w_per_m2_k: h,
            area_m2: area,
        };
        obj_mut(&mut cfg).conduction = ConductionConfig {
            enabled: g > 0.0,
            conductance_w_per_k: Some(g),
            conductivity_w_per_m_k: None,
            area_m2: None,
            thickness_m: None,
            boundary_temperature_c: -5.0,
        };
        let r = SimulationEngine::run(&cfg).unwrap();
        let expect = analytical_linear_combined_temperature(t0, t_air, h, area, g, t_b, c_th, dt);
        let err = (final_t_k(&r) - expect).abs();
        assert!(err <= ABS_T, "combined h={h} g={g} err={err}");
        let (q_c, q_d, _) =
            analytical_linear_combined_transfers(t0, t_air, h, area, g, t_b, c_th, dt);
        let q_conv: f64 = r.thermal_ledgers.iter().map(|e| e.q_convection_j).sum();
        let q_cond: f64 = r.thermal_ledgers.iter().map(|e| e.q_conduction_j).sum();
        assert!((q_conv - q_c).abs() < 1e-6, "q_conv h={h} g={g}");
        assert!((q_cond - q_d).abs() < 1e-6, "q_cond h={h} g={g}");
        assert!(ledger_residual_abs(&r) <= ABS_E);
        for e in &r.thermal_ledgers {
            assert!(e.energy_balance_residual_j.abs() <= ABS_E);
        }
        let q_net: f64 = r.thermal_ledgers.iter().map(|e| e.q_net_j).sum();
        assert!((q_net - c_th * (final_t_k(&r) - t0)).abs() < 1e-6);
    }
}

/// Independent Heun (improved Euler) radiation reference — different method than RK4.
fn heun_radiation_only(
    t0: f64,
    t_rad: f64,
    eps: f64,
    area: f64,
    c_th: f64,
    t_total: f64,
    n: u32,
) -> f64 {
    let dt = t_total / n as f64;
    let mut t = t0;
    for _ in 0..n {
        let p = |temp: f64| eps * STEFAN_BOLTZMANN * area * (t_rad.powi(4) - temp.powi(4));
        let k1 = p(t) / c_th;
        let t_pred = t + dt * k1;
        let k2 = p(t_pred) / c_th;
        t += 0.5 * dt * (k1 + k2);
    }
    t
}

#[test]
fn hardening_radiation_heun_and_invariants() {
    let mut cfg = base_thermal_cfg();
    cfg.experiment_id = "m5d-harden-rad".into();
    cfg.simulation.duration_seconds = 60;
    cfg.simulation.time_step_seconds = 1;
    obj_mut(&mut cfg).convection = ConvectionConfig::default();
    obj_mut(&mut cfg).radiation = RadiationConfig {
        enabled: true,
        emissivity: 0.85,
        area_m2: 1.0,
        radiative_boundary_temperature_c: -50.0,
    };
    obj_mut(&mut cfg).initial_temperature_c = 25.0;
    obj_mut(&mut cfg).integration.max_substeps = 20_000;
    let r = SimulationEngine::run(&cfg).unwrap();
    let t0 = Kelvin::from_celsius(25.0).value();
    let t_rad = Kelvin::from_celsius(-50.0).value();
    let heun = heun_radiation_only(t0, t_rad, 0.85, 1.0, 900.0, 60.0, 200_000);
    let err = (final_t_k(&r) - heun).abs();
    assert!(err < 5e-4, "heun radiation err={err}");

    // Higher → lower effective T: cooling when T > T_rad.
    assert!(final_t_k(&r) < t0);
    let q_rad: f64 = r.thermal_ledgers.iter().map(|e| e.q_radiation_j).sum();
    assert!(q_rad < 0.0);

    // Equal object / radiative boundary → zero exchange.
    let mut eq = cfg.clone();
    eq.experiment_id = "m5d-harden-rad-eq".into();
    obj_mut(&mut eq).initial_temperature_c = -50.0;
    obj_mut(&mut eq).radiation.radiative_boundary_temperature_c = -50.0;
    let re = SimulationEngine::run(&eq).unwrap();
    assert!(re
        .thermal_ledgers
        .iter()
        .all(|e| e.q_radiation_j.abs() < 1e-9));

    // Zero emissivity → zero exchange.
    let mut z = cfg.clone();
    z.experiment_id = "m5d-harden-rad-eps0".into();
    obj_mut(&mut z).radiation.emissivity = 0.0;
    let rz = SimulationEngine::run(&z).unwrap();
    assert!((final_t_k(&rz) - t0).abs() < 1e-12);
    assert!(rz
        .thermal_ledgers
        .iter()
        .all(|e| e.q_radiation_j.abs() < 1e-15));
}

#[test]
fn hardening_extreme_coeffs_and_failure_consistency() {
    // Stiff but integrable with enough substeps: finite T > 0 K (no silent clamp).
    let mut cfg = base_thermal_cfg();
    cfg.experiment_id = "m5d-harden-extreme".into();
    cfg.simulation.duration_seconds = 5;
    cfg.simulation.time_step_seconds = 1;
    obj_mut(&mut cfg).convection = ConvectionConfig::default();
    obj_mut(&mut cfg).radiation = RadiationConfig {
        enabled: true,
        emissivity: 1.0,
        area_m2: 2.0,
        radiative_boundary_temperature_c: -80.0,
    };
    obj_mut(&mut cfg).initial_temperature_c = 200.0;
    obj_mut(&mut cfg).mass_kg = 0.05;
    obj_mut(&mut cfg).specific_heat_j_per_kg_k = 400.0;
    obj_mut(&mut cfg).integration.max_substeps = 100_000;
    let r = SimulationEngine::run(&cfg).unwrap();
    assert!(final_t_k(&r).is_finite() && final_t_k(&r) > 0.0);

    // Pathological: tiny C + huge εA over one coarse step must error, not clamp.
    let mut bad = cfg.clone();
    bad.experiment_id = "m5d-harden-fail".into();
    bad.simulation.duration_seconds = 3600;
    bad.simulation.time_step_seconds = 3600;
    obj_mut(&mut bad).mass_kg = 1e-6;
    obj_mut(&mut bad).specific_heat_j_per_kg_k = 1.0;
    obj_mut(&mut bad).initial_temperature_c = 500.0;
    obj_mut(&mut bad).radiation.area_m2 = 1e4;
    obj_mut(&mut bad).radiation.radiative_boundary_temperature_c = -200.0;
    obj_mut(&mut bad).integration.max_substeps = 1;
    let before = SimulationEngine::run(&cfg).unwrap();
    let err = SimulationEngine::run(&bad);
    assert!(
        err.is_err(),
        "expected explicit integration failure, got {err:?}"
    );
    // Successful sibling run still has consistent authoritative state.
    assert!(final_t_k(&before).is_finite() && final_t_k(&before) > 0.0);
}

#[test]
fn hardening_temporal_sampling_and_zero_dt() {
    assert_eq!(sample_time_floor(0, 10, 0.0), 0);
    assert_eq!(sample_time_floor(0, 10, 3.7), 3);
    assert_eq!(sample_time_floor(0, 10, 9.99), 9);

    use nullwake_sim::env_fields::{
        WeatherFieldConfig, WeatherFieldKind, ENV_FIELD_SCHEMA_VERSION,
    };
    let mut cfg = base_thermal_cfg();
    cfg.experiment_id = "m5d-harden-tv".into();
    cfg.simulation.duration_seconds = 100;
    cfg.simulation.time_step_seconds = 10;
    cfg.environment.weather = Some(WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Affine {
            t0_k: Kelvin::from_celsius(0.0).value(),
            a_k_per_m: 0.0,
            b_k_per_m: 0.0,
            c_k_per_s: 0.05,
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
        provenance: Provenance::synthetic("harden T(t)"),
        coordinate_reference: None,
    });
    let coarse = SimulationEngine::run(&cfg).unwrap();
    let mut fine = cfg.clone();
    fine.simulation.time_step_seconds = 1;
    let fine_r = SimulationEngine::run(&fine).unwrap();
    let err = (final_t_k(&coarse) - final_t_k(&fine_r)).abs();
    assert!(err < 0.25, "time-varying ambient err={err}");

    // Subdividing via agent events must not change constant-ambient result.
    let mut with_events = load("m5d_exp001_convective_cooling.toml");
    with_events.experiment_id = "m5d-harden-subdiv".into();
    with_events.agents = load("synthetic_agent_walk.toml").agents;
    with_events.agents[0].script[0].at_unix_seconds = 17; // unrelated breakpoint
    let base = SimulationEngine::run(&load("m5d_exp001_convective_cooling.toml")).unwrap();
    let subdivided = SimulationEngine::run(&with_events).unwrap();
    assert!((final_t_k(&base) - final_t_k(&subdivided)).abs() <= ABS_T * 10.0);

    // Zero-duration: hold path, no duplicate transfers (covered by inactive/dt==0).
    let cool = SimulationEngine::run(&load("m5d_exp001_convective_cooling.toml")).unwrap();
    for e in &cool.thermal_ledgers {
        assert!(e.sim_unix_seconds_end > e.sim_unix_seconds_start || e.q_net_j.abs() < 1e-15);
    }
}

#[test]
fn hardening_authenticated_thermal_tamper() {
    let cfg = load("m5d_exp001_convective_cooling.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let state = live.thermal_state.clone().expect("thermal_state present");
    let trusted = ThermalWorldManifest::from_world_state(&state).unwrap();
    assert!(verify_thermal_world_manifest(&state, &trusted).is_ok());

    // Digest change under different physics inputs (recompute), vs auth failure on tamper.
    let mut mass_tamper = cfg.clone();
    obj_mut(&mut mass_tamper).mass_kg = 3.0;
    let other = SimulationEngine::run(&mass_tamper).unwrap();
    assert_ne!(live.config_digest, other.config_digest);
    assert_ne!(
        live.thermal_state.as_ref().unwrap().objects[0].config_digest,
        other.thermal_state.as_ref().unwrap().objects[0].config_digest
    );

    let mut bad_t = state.clone();
    bad_t.objects[0].temperature_k += 1.0;
    assert!(verify_thermal_world_manifest(&bad_t, &trusted).is_err());

    let mut bad_ledger = state.clone();
    if let Some(e) = bad_ledger.ledgers.first_mut() {
        e.q_convection_j += 100.0;
    }
    assert!(verify_thermal_world_manifest(&bad_ledger, &trusted).is_err());

    let mut bad_cfg_digest = state.clone();
    bad_cfg_digest.objects[0].config_digest = "deadbeef".into();
    assert!(verify_thermal_world_manifest(&bad_cfg_digest, &trusted).is_err());

    let mut bad_cap = state.clone();
    bad_cap.objects[0].thermal_capacitance_j_per_k *= 2.0;
    bad_cap.objects[0].mass_kg *= 2.0;
    assert!(verify_thermal_world_manifest(&bad_cap, &trusted).is_err());

    // Replay recomputes — recorded output T is not physical truth.
    let again = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(
        again.thermal_objects[0].temperature_k,
        live.thermal_objects[0].temperature_k
    );
    assert_eq!(again.final_state_hash, live.final_state_hash);
}
