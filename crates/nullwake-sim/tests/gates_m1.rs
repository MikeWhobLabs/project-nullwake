//! M1 acceptance gates A–G (H is CLI benchmark).

use std::fs;
use std::path::PathBuf;

use nullwake_sim::compare::CompareReport;
use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::output::RunBundle;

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

/// Gate A: identical input reproducibility.
#[test]
fn gate_a_identical_input_reproducibility() {
    let cfg = load_example("synthetic_flat_env.toml");
    let a = SimulationEngine::run(&cfg).unwrap();
    let b = SimulationEngine::run(&cfg).unwrap();
    let c = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(a, b);
    assert_eq!(b, c);
    assert_eq!(a.final_state_hash, c.final_state_hash);

    let bundle_a =
        SimulationEngine::run_bundle(&cfg, "unix:1".into(), Some("a".into()), None).unwrap();
    let bundle_b =
        SimulationEngine::run_bundle(&cfg, "unix:999".into(), Some("b".into()), None).unwrap();
    // Non-semantic metadata differs; semantic results must match.
    assert_ne!(
        bundle_a.metadata.wall_clock_started_at,
        bundle_b.metadata.wall_clock_started_at
    );
    CompareReport::compare_bundles(&bundle_a, &bundle_b)
        .assert_identical()
        .unwrap();
}

/// Gate B: parameter sensitivity (prescribed fields only).
#[test]
fn gate_b_parameter_sensitivity() {
    let mut cold = load_example("synthetic_flat_env.toml");
    let mut warm = cold.clone();
    cold.environment.ambient_temperature_c = -40.0;
    warm.environment.ambient_temperature_c = -5.0;
    cold.validate().unwrap();
    warm.validate().unwrap();

    let rc = SimulationEngine::run(&cold).unwrap();
    let rw = SimulationEngine::run(&warm).unwrap();
    assert!(
        rw.final_environment.ambient_temperature_c > rc.final_environment.ambient_temperature_c
    );

    let mut calm = load_example("synthetic_flat_env.toml");
    let mut windy = calm.clone();
    calm.environment.wind_speed_m_s = 1.0;
    windy.environment.wind_speed_m_s = 20.0;
    let rca = SimulationEngine::run(&calm).unwrap();
    let rwi = SimulationEngine::run(&windy).unwrap();
    assert!(
        rwi.final_environment.wind_speed_m_s.value() > rca.final_environment.wind_speed_m_s.value()
    );
}

/// Gate C: time-step correctness including uneven duration.
#[test]
fn gate_c_time_step_correctness() {
    let cfg = load_example("synthetic_uneven_duration.toml");
    let result = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(result.duration_seconds, 125);
    assert_eq!(result.time_step_seconds, 60);
    assert_eq!(result.ticks_completed, 2);
    assert_eq!(result.remainder_seconds, 5);
    assert_eq!(
        result.final_environment.sim_unix_seconds,
        cfg.simulation.start_unix_seconds + 120
    );
    assert_eq!(
        result.end_unix_seconds,
        cfg.simulation.start_unix_seconds + 125
    );
}

/// Gate D: seed behavior (no stochastic models in M1).
#[test]
fn gate_d_seed_behavior_documented_noop() {
    let mut a = load_example("synthetic_flat_env.toml");
    let mut b = a.clone();
    a.simulation.seed = 1;
    b.simulation.seed = 2;
    let ra = SimulationEngine::run(&a).unwrap();
    let rb = SimulationEngine::run(&b).unwrap();
    assert!(!ra.seed.stochastic_models_active);
    assert_eq!(ra.final_state_hash, rb.final_state_hash);
    assert_eq!(ra.ticks_completed, rb.ticks_completed);
}

/// Gate E: invalid configuration handling.
#[test]
fn gate_e_invalid_configuration() {
    let mut cfg = load_example("synthetic_flat_env.toml");

    cfg.environment.ambient_temperature_c = -300.0;
    assert!(cfg.validate().is_err());

    cfg = load_example("synthetic_flat_env.toml");
    cfg.environment.wind_speed_m_s = -1.0;
    assert!(cfg.validate().is_err());

    cfg = load_example("synthetic_flat_env.toml");
    cfg.simulation.time_step_seconds = 0;
    assert!(cfg.validate().is_err());

    cfg = load_example("synthetic_flat_env.toml");
    cfg.schema_version = "9.9.9".into();
    assert!(cfg.validate().is_err());

    cfg = load_example("synthetic_flat_env.toml");
    cfg.experiment_id = "  ".into();
    assert!(cfg.validate().is_err());

    let bad_toml = r#"
schema_version = "1.0.0"
experiment_id = "bad"
[engine]
name = "nullwake-sim"
api_version = "1.0.0"
[simulation]
start_unix_seconds = 0
duration_seconds = 10
time_step_seconds = 1
seed = 1
[environment]
ambient_temperature_c = "not-a-number"
wind_speed_m_s = 1.0
wind_direction_deg = 0.0
[environment.provenance]
evidence_class = "synthetic_fixture"
confidence = "unknown"
[terrain]
schema_version = "1.0.0"
[terrain.kind]
type = "flat"
width_cells = 1
height_cells = 1
cell_size_m = 1.0
elevation_m = 0.0
[terrain.provenance]
evidence_class = "synthetic_fixture"
confidence = "unknown"
"#;
    assert!(ExperimentConfig::from_toml_str(bad_toml).is_err());
}

/// Gate F: serialization stability.
#[test]
fn gate_f_serialization_stability() {
    let cfg = load_example("synthetic_flat_env.toml");
    let toml_text = cfg.to_toml_string().unwrap();
    let cfg2 = ExperimentConfig::from_toml_str(&toml_text).unwrap();
    assert_eq!(cfg, cfg2);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("result.json");
    let bundle = SimulationEngine::run_bundle(
        &cfg,
        "unix:0".into(),
        Some(dir.path().display().to_string()),
        Some("test-host".into()),
    )
    .unwrap();
    bundle.write_json(&path).unwrap();
    let loaded = RunBundle::read_json(&path).unwrap();
    assert_eq!(bundle.result, loaded.result);
    assert_eq!(bundle.config, loaded.config);

    // Config file on disk round-trip
    let cfg_path = dir.path().join("config.toml");
    cfg.save_toml(&cfg_path).unwrap();
    let from_disk = ExperimentConfig::load_toml(&cfg_path).unwrap();
    assert_eq!(cfg, from_disk);
    assert!(fs::metadata(&path).unwrap().len() > 0);
}

/// Gate G: clean execution invariants (no network/graphics dependencies in core path).
#[test]
#[allow(clippy::bool_assert_comparison)] // Explicit boolean invariant assertion preserved from upstream gate
fn gate_g_clean_execution() {
    let cfg = load_example("synthetic_flat_env.toml");
    let result = SimulationEngine::run(&cfg).unwrap();
    assert!(result.ticks_completed > 0);
    assert_eq!(result.seed.stochastic_models_active, false);
    // Engine completes without interactive input; this test itself is the proof.
}
