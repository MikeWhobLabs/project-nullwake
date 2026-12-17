//! M5B acceptance gates A–T + environmental field experiments 001–012.

use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::coords::CoordinateReference;
use nullwake_sim::decision::DecisionLogManifest;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::env_fields::{
    grid_from_affine, grid_from_sinusoidal, EnvFieldProvenanceCategory, EnvSampleErrorKind,
    WeatherFieldConfig, WeatherFieldKind, WindVector, CALM_SPEED_EPS, ENV_FIELD_SCHEMA_VERSION,
};
use nullwake_sim::error::NullwakeError;
use nullwake_sim::hashutil::hash_json;
use nullwake_sim::provenance::Provenance;
use nullwake_sim::units::Kelvin;
use std::path::PathBuf;

const ABS_T: f64 = 1e-9; // kelvin — O(250 K) affine with O(100) coords
const ABS_W: f64 = 1e-12; // m/s wind components

struct NumCheck {
    name: &'static str,
    expected: f64,
    computed: f64,
    tol: f64,
}

impl NumCheck {
    fn assert_ok(&self) {
        let err = (self.computed - self.expected).abs();
        assert!(
            err <= self.tol,
            "{}: expected={}, computed={}, abs_err={}, tol={}",
            self.name,
            self.expected,
            self.computed,
            err,
            self.tol
        );
    }
}

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("configs/examples")
}

fn load(name: &str) -> ExperimentConfig {
    let path = examples_dir().join(name);
    ExperimentConfig::load_toml(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn constant_field() -> WeatherFieldConfig {
    WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Constant {
            temperature_c: -20.0,
            wind_u_m_s: 5.0, // eastward → from 270°
            wind_v_m_s: 0.0,
        },
        provenance: Provenance::synthetic("m5b constant; not historical weather"),
        coordinate_reference: Some(CoordinateReference::local_cartesian_default()),
    }
}

fn affine_field() -> WeatherFieldConfig {
    WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Affine {
            t0_k: 250.0,
            a_k_per_m: 0.01,
            b_k_per_m: -0.005,
            c_k_per_s: 0.001,
            u0_m_s: 1.0,
            d_per_s: 0.0,
            e_per_s: 0.0,
            f_m_per_s2: 0.0,
            v0_m_s: -2.0,
            g_per_s: 0.0,
            h_per_s: 0.0,
            i_m_per_s2: 0.0,
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: 100.0,
            max_y_m: 100.0,
            t_min_unix: 0,
            t_max_unix: 3600,
        },
        provenance: Provenance::synthetic("m5b affine; not historical weather"),
        coordinate_reference: Some(CoordinateReference::local_cartesian_default()),
    }
}

fn sinusoidal_field() -> WeatherFieldConfig {
    WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Sinusoidal {
            t0_k: 260.0,
            amp_t_k: 5.0,
            u0_m_s: 0.0,
            amp_u_m_s: 2.0,
            v0_m_s: 0.0,
            amp_v_m_s: 1.5,
            wavelength_x_m: 100.0,
            wavelength_y_m: 80.0,
            period_s: 600.0,
            phase_rad: 0.0,
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: 100.0,
            max_y_m: 100.0,
            t_min_unix: 0,
            t_max_unix: 3600,
        },
        provenance: Provenance::synthetic("m5b sinusoidal; not historical weather"),
        coordinate_reference: Some(CoordinateReference::local_cartesian_default()),
    }
}

fn grid_affine_cfg(spacing: f64, n: u32, times: Vec<i64>) -> WeatherFieldConfig {
    let (tk, uu, vv) = grid_from_affine(
        250.0, 0.01, -0.005, 0.001, 1.0, 0.0, 0.0, 0.0, -2.0, 0.0, 0.0, 0.0, 0.0, 0.0, spacing, n,
        n, &times,
    );
    WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Grid {
            origin_x_m: 0.0,
            origin_y_m: 0.0,
            spacing_x_m: spacing,
            spacing_y_m: spacing,
            width_nodes: n,
            height_nodes: n,
            times_unix: times,
            temperature_k: tk,
            wind_u_m_s: uu,
            wind_v_m_s: vv,
        },
        provenance: Provenance::synthetic("m5b grid from affine; not historical weather"),
        coordinate_reference: Some(CoordinateReference::local_cartesian_default()),
    }
}

#[test]
fn gate_a_m0_m5a_compatible() {
    assert!(SimulationEngine::run(&load("synthetic_flat_env.toml")).is_ok());
    assert!(SimulationEngine::run(&load("m5a_exp002_inclined.toml")).is_ok());
    assert!(SimulationEngine::run(&load("m4d_factor_d.toml")).is_ok());
}

#[test]
fn gate_b_sampling_independent_of_agents() {
    let field = affine_field().instantiate().unwrap();
    let a = field.sample(10.0, 20.0, 100).unwrap();
    let b = field.sample(10.0, 20.0, 100).unwrap();
    assert_eq!(a, b);
    // Order of other samples does not matter.
    let _ = field.sample(0.0, 0.0, 0).unwrap();
    let c = field.sample(10.0, 20.0, 100).unwrap();
    assert_eq!(a, c);
}

#[test]
fn gate_c_k_l_wind_conventions() {
    let east = WindVector::new(5.0, 0.0);
    assert!((east.speed() - 5.0).abs() < ABS_W);
    assert!((east.meteorological_direction_deg().unwrap() - 270.0).abs() < 1e-9);

    let south = WindVector::new(0.0, -3.0);
    assert!((south.meteorological_direction_deg().unwrap() - 0.0).abs() < 1e-9);

    let north = WindVector::new(0.0, 2.0);
    assert!((north.meteorological_direction_deg().unwrap() - 180.0).abs() < 1e-9);

    let west = WindVector::new(-4.0, 0.0);
    assert!((west.meteorological_direction_deg().unwrap() - 90.0).abs() < 1e-9);

    let calm = WindVector::new(0.0, 0.0);
    assert!(calm.is_calm());
    assert!(calm.meteorological_direction_deg().is_none());

    let near = WindVector::new(CALM_SPEED_EPS * 0.5, 0.0);
    assert!(near.is_calm());
    assert!(near.meteorological_direction_deg().is_none());

    let round = WindVector::from_speed_and_from_direction(5.0, 270.0).unwrap();
    NumCheck {
        name: "u_roundtrip",
        expected: 5.0,
        computed: round.u_m_s,
        tol: ABS_W,
    }
    .assert_ok();
    NumCheck {
        name: "v_roundtrip",
        expected: 0.0,
        computed: round.v_m_s,
        tol: ABS_W,
    }
    .assert_ok();
}

#[test]
fn gate_d_exp001_constant_compatibility() {
    let field = constant_field().instantiate().unwrap();
    let s = field.sample(50.0, 50.0, 123).unwrap();
    NumCheck {
        name: "T",
        expected: Kelvin::from_celsius(-20.0).value(),
        computed: s.temperature_k,
        tol: ABS_T,
    }
    .assert_ok();
    NumCheck {
        name: "u",
        expected: 5.0,
        computed: s.wind_u_m_s,
        tol: ABS_W,
    }
    .assert_ok();
    assert_eq!(
        s.provenance_category,
        EnvFieldProvenanceCategory::SyntheticConstant
    );

    // Legacy config without weather block matches constant ambient.
    let cfg = load("synthetic_flat_env.toml");
    assert!(cfg.environment.weather.is_none());
    let r = SimulationEngine::run(&cfg).unwrap();
    assert!((r.final_environment.ambient_temperature_c - (-20.0)).abs() < 1e-6);
    assert!((r.final_environment.wind_speed_m_s.value() - 5.0).abs() < 1e-9);
}

#[test]
fn gate_e_exp002_affine_analytical() {
    let field = affine_field().instantiate().unwrap();
    let x = 40.0;
    let y = 20.0;
    let t = 100i64;
    let s = field.sample(x, y, t).unwrap();
    let tk = 250.0 + 0.01 * x - 0.005 * y + 0.001 * (t as f64);
    NumCheck {
        name: "T",
        expected: tk,
        computed: s.temperature_k,
        tol: ABS_T,
    }
    .assert_ok();
    NumCheck {
        name: "u",
        expected: 1.0,
        computed: s.wind_u_m_s,
        tol: ABS_W,
    }
    .assert_ok();
    NumCheck {
        name: "v",
        expected: -2.0,
        computed: s.wind_v_m_s,
        tol: ABS_W,
    }
    .assert_ok();
}

#[test]
fn gate_f_exp003_nonlinear_analytical() {
    let field = sinusoidal_field().instantiate().unwrap();
    let x = 25.0;
    let y = 40.0;
    let t = 150i64;
    let sx = (std::f64::consts::TAU * x / 100.0).sin();
    let sy = (std::f64::consts::TAU * y / 80.0).sin();
    let st = (std::f64::consts::TAU * (t as f64) / 600.0).sin();
    let wave = sx * sy * st;
    let s = field.sample(x, y, t).unwrap();
    NumCheck {
        name: "T",
        expected: 260.0 + 5.0 * wave,
        computed: s.temperature_k,
        tol: ABS_T,
    }
    .assert_ok();
    NumCheck {
        name: "u",
        expected: 2.0 * wave,
        computed: s.wind_u_m_s,
        tol: ABS_W,
    }
    .assert_ok();
    NumCheck {
        name: "v",
        expected: 1.5 * wave,
        computed: s.wind_v_m_s,
        tol: ABS_W,
    }
    .assert_ok();
}

#[test]
fn gate_g_h_exp004_gridded_affine_interp() {
    let times = vec![0, 100, 200];
    let field = grid_affine_cfg(10.0, 11, times).instantiate().unwrap();
    for (x, y, t) in [
        (0.0, 0.0, 0i64),
        (35.0, 47.5, 50),
        (100.0, 100.0, 200),
        (12.3, 88.7, 150),
    ] {
        let s = field.sample(x, y, t).unwrap();
        let tk = 250.0 + 0.01 * x - 0.005 * y + 0.001 * (t as f64);
        NumCheck {
            name: "grid_T",
            expected: tk,
            computed: s.temperature_k,
            tol: ABS_T,
        }
        .assert_ok();
        NumCheck {
            name: "grid_u",
            expected: 1.0,
            computed: s.wind_u_m_s,
            tol: ABS_W,
        }
        .assert_ok();
        NumCheck {
            name: "grid_v",
            expected: -2.0,
            computed: s.wind_v_m_s,
            tol: ABS_W,
        }
        .assert_ok();
    }
}

#[test]
fn gate_i_exp005_spatial_boundaries() {
    let field = grid_affine_cfg(10.0, 3, vec![0, 100])
        .instantiate()
        .unwrap();
    for (x, y) in [
        (0.0, 0.0),
        (20.0, 0.0),
        (0.0, 20.0),
        (20.0, 20.0),
        (10.0, 10.0),
    ] {
        assert!(field.sample(x, y, 50).is_ok(), "{x},{y}");
    }
    assert_eq!(
        field.sample(-0.01, 10.0, 50).unwrap_err().kind,
        EnvSampleErrorKind::OutOfDomain
    );
    assert_eq!(
        field.sample(f64::NAN, 0.0, 0).unwrap_err().kind,
        EnvSampleErrorKind::NonFiniteCoordinate
    );
}

#[test]
fn gate_j_exp006_temporal_boundaries() {
    let field = grid_affine_cfg(10.0, 3, vec![0, 100, 200])
        .instantiate()
        .unwrap();
    assert!(field.sample(10.0, 10.0, 0).is_ok());
    assert!(field.sample(10.0, 10.0, 200).is_ok());
    assert!(field.sample(10.0, 10.0, 100).is_ok());
    assert_eq!(
        field.sample(10.0, 10.0, -1).unwrap_err().kind,
        EnvSampleErrorKind::OutOfTemporalRange
    );
    assert_eq!(
        field.sample(10.0, 10.0, 201).unwrap_err().kind,
        EnvSampleErrorKind::OutOfTemporalRange
    );
}

#[test]
fn sample_rejects_nonpositive_temperature_from_valid_affine() {
    // Config is valid (t0_k > 0), but T = 10 - 1*x reaches ≤ 0 at x >= 10.
    let cfg = WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Affine {
            t0_k: 10.0,
            a_k_per_m: -1.0,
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
            t_max_unix: 100,
        },
        provenance: Provenance::synthetic("sample-time T validity"),
        coordinate_reference: None,
    };
    assert!(cfg.validate().is_ok());
    let field = cfg.instantiate().unwrap();
    assert!(field.sample(5.0, 0.0, 0).is_ok()); // T = 5 K
    let err = field.sample(10.0, 0.0, 0).unwrap_err();
    assert_eq!(err.kind, EnvSampleErrorKind::NonPositiveTemperature);
    let err = field.sample(50.0, 0.0, 0).unwrap_err();
    assert_eq!(err.kind, EnvSampleErrorKind::NonPositiveTemperature);
}

#[test]
fn temporal_precision_is_integer_unix_seconds() {
    // Authoritative clock is i64 seconds — sampler echoes the exact integer; no rounding API.
    let field = constant_field().instantiate().unwrap();
    for t in [0i64, 1, 42, 3599] {
        let s = field.sample(10.0, 10.0, t).unwrap();
        assert_eq!(s.sim_unix_seconds, t);
    }
    // Grid temporal interpolation uses exact integer brackets (e.g. t=50 between 0 and 100).
    let g = grid_affine_cfg(10.0, 3, vec![0, 100])
        .instantiate()
        .unwrap();
    let s = g.sample(10.0, 10.0, 50).unwrap();
    assert_eq!(s.sim_unix_seconds, 50);
}

#[test]
fn gate_m_exp012_invalid_configs() {
    let mut bad = grid_affine_cfg(10.0, 3, vec![0, 100]);
    if let WeatherFieldKind::Grid { spacing_x_m, .. } = &mut bad.kind {
        *spacing_x_m = 0.0;
    }
    assert!(bad.validate().is_err());

    let mut bad_t = grid_affine_cfg(10.0, 3, vec![0, 100]);
    if let WeatherFieldKind::Grid { times_unix, .. } = &mut bad_t.kind {
        *times_unix = vec![10, 5];
    }
    assert!(bad_t.validate().is_err());

    let mut bad_temp = affine_field();
    if let WeatherFieldKind::Affine { t0_k, .. } = &mut bad_temp.kind {
        *t0_k = -1.0;
    }
    assert!(bad_temp.validate().is_err());

    let mut bad_period = sinusoidal_field();
    if let WeatherFieldKind::Sinusoidal { period_s, .. } = &mut bad_period.kind {
        *period_s = 0.0;
    }
    assert!(bad_period.validate().is_err());
}

#[test]
fn gate_n_exp008_resolution_sensitivity() {
    let times_c = vec![0, 300, 600];
    let times_f = vec![0, 100, 200, 300, 400, 500, 600];
    let (tk_c, uu_c, vv_c) = grid_from_sinusoidal(
        260.0, 5.0, 0.0, 2.0, 0.0, 1.5, 100.0, 80.0, 600.0, 0.0, 0.0, 0.0, 25.0, 5, 5, &times_c,
    );
    let (tk_f, uu_f, vv_f) = grid_from_sinusoidal(
        260.0, 5.0, 0.0, 2.0, 0.0, 1.5, 100.0, 80.0, 600.0, 0.0, 0.0, 0.0, 5.0, 21, 21, &times_f,
    );
    let coarse = WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Grid {
            origin_x_m: 0.0,
            origin_y_m: 0.0,
            spacing_x_m: 25.0,
            spacing_y_m: 25.0,
            width_nodes: 5,
            height_nodes: 5,
            times_unix: times_c,
            temperature_k: tk_c,
            wind_u_m_s: uu_c,
            wind_v_m_s: vv_c,
        },
        provenance: Provenance::synthetic("coarse"),
        coordinate_reference: None,
    }
    .instantiate()
    .unwrap();
    let fine = WeatherFieldConfig {
        schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
        kind: WeatherFieldKind::Grid {
            origin_x_m: 0.0,
            origin_y_m: 0.0,
            spacing_x_m: 5.0,
            spacing_y_m: 5.0,
            width_nodes: 21,
            height_nodes: 21,
            times_unix: times_f,
            temperature_k: tk_f,
            wind_u_m_s: uu_f,
            wind_v_m_s: vv_f,
        },
        provenance: Provenance::synthetic("fine"),
        coordinate_reference: None,
    }
    .instantiate()
    .unwrap();
    let analytical = sinusoidal_field().instantiate().unwrap();

    let pts = [(12.5, 37.5, 150i64), (40.0, 60.0, 250), (75.0, 25.0, 450)];
    let mut max_c_t = 0.0f64;
    let mut max_f_t = 0.0f64;
    let mut max_c_u = 0.0f64;
    let mut max_f_u = 0.0f64;
    for (x, y, t) in pts {
        let ref_s = analytical.sample(x, y, t).unwrap();
        let sc = coarse.sample(x, y, t).unwrap();
        let sf = fine.sample(x, y, t).unwrap();
        max_c_t = max_c_t.max((sc.temperature_k - ref_s.temperature_k).abs());
        max_f_t = max_f_t.max((sf.temperature_k - ref_s.temperature_k).abs());
        max_c_u = max_c_u.max((sc.wind_u_m_s - ref_s.wind_u_m_s).abs());
        max_f_u = max_f_u.max((sf.wind_u_m_s - ref_s.wind_u_m_s).abs());
    }
    eprintln!(
        "exp008 resolution: T_err coarse={max_c_t:.6e} fine={max_f_t:.6e}; u_err coarse={max_c_u:.6e} fine={max_f_u:.6e}"
    );
    assert!(max_f_t < max_c_t, "fine T error should improve");
    assert!(max_f_u < max_c_u, "fine u error should improve");
}

#[test]
fn gate_o_coordinate_compatible() {
    let w = affine_field();
    let cr = w.coordinate_reference.as_ref().unwrap();
    assert_eq!(cr.coordinate_system_id, "nullwake_local_cartesian_v1");
    cr.validate().unwrap();
}

#[test]
fn gate_p_exp009_observation_isolation() {
    let mut cfg = load("synthetic_agent_walk.toml");
    cfg.environment.weather = Some(affine_field());
    cfg.assumptions
        .push("M5B weather field; descriptive only.".into());
    let r = SimulationEngine::run(&cfg).unwrap();
    for a in &r.agents {
        for o in &a.observations {
            let v = serde_json::to_value(o).unwrap();
            let s = v.to_string();
            assert!(!s.contains("temperature_k"));
            assert!(!s.contains("times_unix"));
            assert!(!s.contains("wind_u_m_s"));
            assert!(!s.contains("Affine"));
            // Local scalars present.
            assert!(v.get("ambient_temperature_c").is_some());
        }
    }
}

#[test]
fn gate_q_exp010_replay_and_provenance() {
    let mut cfg = load("synthetic_flat_env.toml");
    cfg.experiment_id = "m5b-exp010".into();
    cfg.environment.weather = Some(affine_field());
    let live = SimulationEngine::run(&cfg).unwrap();
    let again = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(live.final_state_hash, again.final_state_hash);
    assert_eq!(live.config_digest, again.config_digest);
    assert!(live.final_environment.weather.is_some());
    let d0 = live
        .final_environment
        .weather
        .as_ref()
        .unwrap()
        .data_digest
        .clone();

    let mut cfg2 = cfg.clone();
    if let Some(WeatherFieldKind::Affine { a_k_per_m, .. }) =
        cfg2.environment.weather.as_mut().map(|w| &mut w.kind)
    {
        *a_k_per_m = 0.02;
    }
    let other = SimulationEngine::run(&cfg2).unwrap();
    assert_ne!(live.config_digest, other.config_digest);
    assert_ne!(
        d0,
        other
            .final_environment
            .weather
            .as_ref()
            .unwrap()
            .data_digest
    );

    // Authenticated decision tamper still rejected on agent experiment.
    let mut walk = load("synthetic_agent_walk.toml");
    walk.environment.weather = Some(constant_field());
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
fn gate_r_exp011_legacy_unchanged() {
    let r = SimulationEngine::run(&load("synthetic_agent_walk.toml")).unwrap();
    assert_eq!(
        r.agents[0].final_state.position,
        nullwake_sim::space::Position2::new(60.0, 20.0)
    );
    assert_eq!(
        r.final_state_hash,
        "913f1090ea6f686ad93b5d602d574d152130037eba6a4ea682d096dc70ca6440"
    );
}

#[test]
fn gate_s_no_weather_movement_coupling() {
    let a = load("synthetic_agent_walk.toml");
    let mut b = a.clone();
    b.environment.weather = Some(affine_field());
    let ra = SimulationEngine::run(&a).unwrap();
    let rb = SimulationEngine::run(&b).unwrap();
    assert_eq!(
        ra.agents[0].final_state.position,
        rb.agents[0].final_state.position
    );
    // Config identity differs.
    assert_ne!(ra.config_digest, rb.config_digest);
}

#[test]
fn gate_t_no_historical_claims() {
    let f = affine_field().instantiate().unwrap();
    assert_ne!(
        f.provenance.evidence_class,
        nullwake_sim::provenance::EvidenceClass::DocumentedObservation
    );
    let notes = f.provenance.notes.unwrap_or_default().to_lowercase();
    assert!(notes.contains("not historical") || notes.contains("synthetic"));
}

#[test]
fn digest_changes_with_grid_values() {
    let g1 = grid_affine_cfg(10.0, 3, vec![0, 100]);
    let mut g2 = g1.clone();
    if let WeatherFieldKind::Grid { temperature_k, .. } = &mut g2.kind {
        temperature_k[0] += 1.0;
    }
    assert_ne!(
        g1.instantiate().unwrap().data_digest,
        g2.instantiate().unwrap().data_digest
    );
    let _ = hash_json(&g1);
}
