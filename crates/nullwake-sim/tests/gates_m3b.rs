//! M3B acceptance gates A–N (deterministic mock path; live inference excluded).

use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::decision::DecisionLogManifest;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::error::NullwakeError;
use nullwake_sim::inference::InferenceAdapter;
use nullwake_sim::inference::{
    parse_structured_output, CancelFlag, DecisionRequest, InferenceFailureKind, MockBehavior,
    MockInferenceAdapter, ValidationStatus, DECISION_OUTPUT_SCHEMA_VERSION,
};
use nullwake_sim::policy::{DecisionOutcomeKind, PolicyActionRequest};
use nullwake_sim::policy_compare::PolicyCompareReport;
use nullwake_sim::proposal::validate_proposal;
use nullwake_sim::provenance::Provenance;
use nullwake_sim::space::{DomainBounds, Position2};
use nullwake_sim::terrain::{TerrainConfig, TerrainKind, TERRAIN_SCHEMA_VERSION};
use std::path::PathBuf;
use std::time::Instant;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("configs/examples")
}

fn load(name: &str) -> ExperimentConfig {
    let path = examples_dir().join(name);
    ExperimentConfig::load_toml(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn domain_100() -> DomainBounds {
    let terrain = TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.to_string(),
        kind: TerrainKind::Flat {
            width_cells: 20,
            height_cells: 20,
            cell_size_m: 5.0,
            elevation_m: 100.0,
        },
        provenance: Provenance::synthetic("gate"),
        coordinate_reference: None,
    }
    .instantiate()
    .unwrap();
    DomainBounds::from_terrain(&terrain)
}

#[test]
fn gate_a_m3a_baseline_still_green() {
    let r = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    assert_eq!(r.agents[0].final_state.position, Position2::new(60.0, 20.0));
}

#[test]
fn gate_b_exp001_mock_nav_and_no_hidden_mutation() {
    let r = SimulationEngine::run(&load("m3b_exp001_mock_nav.toml")).unwrap();
    assert_eq!(r.agents[0].final_state.position, Position2::new(60.0, 20.0));
    assert!(r
        .decision_log
        .iter()
        .any(|d| { matches!(d.selected_action, PolicyActionRequest::WalkTo { .. }) }));
    assert!(r
        .decision_log
        .iter()
        .any(|d| d.outcome == DecisionOutcomeKind::GoalSatisfied));
    for d in &r.decision_log {
        assert!(d.inference.is_some());
        // Observation remains the bounded contract only.
        assert_eq!(d.observation.agent_id, "hiker-1");
    }
}

#[test]
fn gate_c_mock_provider_reproducible() {
    let cfg = load("m3b_exp001_mock_nav.toml");
    let a = SimulationEngine::run(&cfg).unwrap();
    let b = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(a.final_state_hash, b.final_state_hash);
    assert_eq!(a.decision_log, b.decision_log);
}

#[test]
fn gate_d_recorded_replay_without_provider() {
    let cfg = load("m3b_exp001_mock_nav.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let replayed = SimulationEngine::run_with_decision_replay(&cfg, &live.decision_log).unwrap();
    assert_eq!(live.final_state_hash, replayed.final_state_hash);
    assert_eq!(
        live.agents[0].final_state.position,
        replayed.agents[0].final_state.position
    );
    assert_eq!(live.agents[0].trajectory, replayed.agents[0].trajectory);
}

#[test]
fn gate_e_invalid_outputs_cannot_bypass_validation() {
    let domain = domain_100();
    let mut adapter = MockInferenceAdapter::new(MockBehavior::MalformedOutput);
    let obs = nullwake_sim::observation::AgentObservation {
        schema_version: "1.1.0".into(),
        sim_unix_seconds: 0,
        agent_id: "hiker-1".into(),
        self_position: Position2::new(0.0, 0.0),
        self_orientation_deg: 0.0,
        movement_status: nullwake_sim::agent::MovementStatus::Stationary,
        position_knowledge: nullwake_sim::observation::KnowledgeSource::DirectObservation,
        ambient_temperature_c: -20.0,
        wind_speed_m_s: 0.0,
        wind_direction_deg: 0.0,
        goals: vec![],
        available_actions: vec![
            nullwake_sim::observation::AvailableActionSpec::Wait,
            nullwake_sim::observation::AvailableActionSpec::WalkTo,
            nullwake_sim::observation::AvailableActionSpec::Stop,
        ],
        last_action_outcome: None,
        peers: vec![],
        inbox: vec![],
        resources: vec![],
        last_resource_outcome: None,
        ground_elevation_m: None,
        movement_mode: None,
        local_terrain_slope_deg: None,
        remaining_surface_distance_m: None,
    };
    let req = DecisionRequest::new(
        "hiker-1",
        0,
        0,
        0,
        obs.clone(),
        "sys".into(),
        "profile".into(),
    )
    .unwrap();
    let resp = adapter.infer(&req, &CancelFlag::new()).unwrap();
    assert!(parse_structured_output(&resp.raw_text).is_err());

    // Out-of-bounds walk_to rejected even with valid JSON envelope.
    let bad = nullwake_sim::inference::StructuredDecisionOutput {
        schema_version: DECISION_OUTPUT_SCHEMA_VERSION.to_string(),
        request_id: req.request_id.clone(),
        action: PolicyActionRequest::WalkTo {
            x_m: 9999.0,
            y_m: 9999.0,
        },
        rationale: Some("bad".into()),
        outcome_hint: Some("action_requested".into()),
    };
    let err = validate_proposal(&bad, &req.request_id, &obs, &domain).unwrap_err();
    assert_eq!(err.kind, InferenceFailureKind::InvalidAction);

    // Stale request_id rejected.
    let mut stale = bad.clone();
    stale.request_id = "not-the-request".into();
    stale.action = PolicyActionRequest::None;
    let err = validate_proposal(&stale, &req.request_id, &obs, &domain).unwrap_err();
    assert_eq!(err.kind, InferenceFailureKind::StaleResponse);
}

#[test]
fn gate_f_provider_failures_explicit() {
    let err = SimulationEngine::run(&load("m3b_exp002_malformed.toml")).unwrap_err();
    assert!(matches!(err, NullwakeError::PolicyFailure(_)));
    assert!(
        err.to_string().contains("MalformedResponse")
            || err.to_string().contains("malformed")
            || err.to_string().contains("JSON")
            || err.to_string().contains("NOT JSON")
            || err.to_string().contains("no JSON")
    );

    let err = SimulationEngine::run(&load("m3b_exp003_timeout.toml")).unwrap_err();
    assert!(matches!(err, NullwakeError::PolicyFailure(_)));
    assert!(
        err.to_string().contains("Timeout") || err.to_string().contains("timed out"),
        "got {err}"
    );
}

#[test]
fn gate_g_sim_time_independent_of_inference_latency() {
    let cfg = load("m3b_exp001_mock_nav.toml");
    let started = Instant::now();
    let r = SimulationEngine::run(&cfg).unwrap();
    let wall = started.elapsed();
    assert_eq!(r.duration_seconds, 120);
    assert_eq!(r.end_unix_seconds, 120);
    // Inference latency is recorded separately and does not extend sim duration.
    let infer_ms: u64 = r
        .decision_log
        .iter()
        .filter_map(|d| d.inference.as_ref())
        .map(|i| i.wall_clock_latency_ms)
        .sum();
    assert!(infer_ms > 0);
    let _ = wall;
}

#[test]
fn gate_h_versions_recorded() {
    let r = SimulationEngine::run(&load("m3b_exp001_mock_nav.toml")).unwrap();
    let inf = r.decision_log[0].inference.as_ref().unwrap();
    assert_eq!(inf.prompt_system_version, "1.0.0");
    assert_eq!(inf.prompt_profile_id, "neutral_synthetic");
    assert_eq!(inf.prompt_profile_version, "1.0.0");
    assert_eq!(inf.provider_id, "mock");
    assert!(!inf.model_id.is_empty());
    assert_eq!(inf.validation_status, ValidationStatus::Accepted);
}

#[test]
fn gate_i_trusted_manifest_intact() {
    let cfg = load("m3b_exp001_mock_nav.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
    let ok = SimulationEngine::run_with_decision_replay_authenticated(
        &cfg,
        &live.decision_log,
        &trusted,
    )
    .unwrap();
    assert_eq!(ok.final_state_hash, live.final_state_hash);

    let mut tampered = live.decision_log.clone();
    if let PolicyActionRequest::WalkTo { x_m, .. } = &mut tampered[0].selected_action {
        *x_m += 1.0;
    }
    let err = SimulationEngine::run_with_decision_replay_authenticated(&cfg, &tampered, &trusted)
        .unwrap_err();
    assert!(err.to_string().contains("digest mismatch"));
}

#[test]
fn gate_j_policy_comparison_matched_conditions() {
    let goal_seek = SimulationEngine::run(&load("m3b_exp005_compare_goal_seek.toml")).unwrap();
    let mock_llm = SimulationEngine::run(&load("m3b_exp001_mock_nav.toml")).unwrap();
    assert_eq!(goal_seek.duration_seconds, mock_llm.duration_seconds);
    assert_eq!(goal_seek.seed.seed, mock_llm.seed.seed);
    let report =
        PolicyCompareReport::compare(&goal_seek, &mock_llm, Some(Position2::new(60.0, 20.0)), 0.0);
    assert!(report.left.goal_completed);
    assert!(report.right.goal_completed);
    assert_eq!(report.left.final_position, report.right.final_position);
    // Identical-path control: same physical hash under matched conditions.
    assert!(report.same_final_state_hash);
}

#[test]
fn gate_j_policy_comparison_detects_divergence() {
    let nav = SimulationEngine::run(&load("m3b_exp001_mock_nav.toml")).unwrap();
    let away = SimulationEngine::run(&load("m3b_exp005_compare_away.toml")).unwrap();
    assert_eq!(nav.duration_seconds, away.duration_seconds);
    assert_eq!(nav.seed.seed, away.seed.seed);
    assert_eq!(
        nav.agents[0].initial_state.position,
        away.agents[0].initial_state.position
    );

    let report = PolicyCompareReport::compare(&nav, &away, Some(Position2::new(60.0, 20.0)), 0.0);
    assert!(report.left.goal_completed);
    assert!(!report.right.goal_completed);
    assert_ne!(report.left.final_position, report.right.final_position);
    assert!(!report.same_final_state_hash);
    assert_ne!(
        report.left.physical_arrival_unix_seconds,
        report.right.physical_arrival_unix_seconds
    );
    // First selected actions differ (goal walk vs away walk).
    assert_ne!(
        nav.decision_log[0].selected_action,
        away.decision_log[0].selected_action
    );
    assert_ne!(nav.agents[0].trajectory, away.agents[0].trajectory);
    assert_eq!(
        away.agents[0].final_state.position,
        Position2::new(10.0, 80.0)
    );
}

#[test]
fn gate_k_live_inference_feature_isolated() {
    // Without live-inference, openai_compatible construction fails at runtime.
    let cfg = load("m3b_exp006_live_optional.toml");
    #[cfg(not(feature = "live-inference"))]
    {
        let err = SimulationEngine::run(&cfg).unwrap_err();
        assert!(err.to_string().contains("live-inference"), "got {err}");
    }
    #[cfg(feature = "live-inference")]
    {
        // Live run is optional; only assert config validates.
        cfg.validate().unwrap();
    }
}

#[test]
fn gate_l_scripted_and_goal_seek_remain() {
    let scripted = SimulationEngine::run(&load("synthetic_agent_walk.toml")).unwrap();
    assert!(scripted.decision_log.is_empty());
    let seek = SimulationEngine::run(&load("m3a_exp001_autonomous_nav.toml")).unwrap();
    assert!(!seek.decision_log.is_empty());
}

#[test]
fn gate_m_no_hidden_state_in_observations() {
    let r = SimulationEngine::run(&load("m3b_exp001_mock_nav.toml")).unwrap();
    for d in &r.decision_log {
        let json = serde_json::to_value(&d.observation).unwrap();
        let obj = json.as_object().unwrap();
        for key in obj.keys() {
            assert!(
                !["terrain", "rng", "pending", "other_agents", "script_queue"]
                    .contains(&key.as_str()),
                "unexpected key {key}"
            );
        }
    }
}

#[test]
fn gate_n_bounded_retries_and_no_loops() {
    let r = SimulationEngine::run(&load("m3b_exp001_mock_nav.toml")).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for d in &r.decision_log {
        assert!(seen.insert(d.sim_unix_seconds));
    }
    // Config max_retries cannot exceed MAX_INFERENCE_RETRIES.
    let mut cfg = load("m3b_exp001_mock_nav.toml");
    if let Some(nullwake_sim::config::AgentPolicyConfig::ExternalLlm { max_retries, .. }) =
        cfg.agents[0].policy.as_mut()
    {
        *max_retries = 99;
    }
    assert!(cfg.validate().is_err());
}

#[test]
fn exp004_replay_hash_stable() {
    let cfg = load("m3b_exp001_mock_nav.toml");
    let live = SimulationEngine::run(&cfg).unwrap();
    let replayed = SimulationEngine::run_with_decision_replay(&cfg, &live.decision_log).unwrap();
    assert_eq!(live.final_state_hash, replayed.final_state_hash);
    eprintln!("m3b exp004 live hash {}", live.final_state_hash);
}

#[test]
fn live_result_replays_without_provider_if_present() {
    // Produced by optional live run; skips cleanly when absent (CI default).
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("runs/m3b-006-live/result.json");
    if !path.exists() {
        return;
    }
    let text = std::fs::read_to_string(&path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let result_val = if v.get("result").is_some() {
        v["result"].clone()
    } else {
        v
    };
    let live: nullwake_sim::SimulationResult = serde_json::from_value(result_val).unwrap();
    let cfg = load("m3b_exp006_live_optional.toml");
    // Replay must not require live-inference feature or a running server.
    let replayed = SimulationEngine::run_with_decision_replay(&cfg, &live.decision_log).unwrap();
    // M4C includes the resource ledger in final_state_hash; pre-1.4.0 artifacts
    // store an older hash. Always compare physical agent finals; hash when schemas align.
    assert_eq!(
        live.agents
            .iter()
            .map(|a| &a.final_state)
            .collect::<Vec<_>>(),
        replayed
            .agents
            .iter()
            .map(|a| &a.final_state)
            .collect::<Vec<_>>()
    );
    if live.schema_version == nullwake_sim::output::OUTPUT_SCHEMA_VERSION {
        assert_eq!(live.final_state_hash, replayed.final_state_hash);
    }
    let trusted = DecisionLogManifest::from_log(&live.decision_log, Some(&cfg)).unwrap();
    let mut tampered = live.decision_log.clone();
    if let PolicyActionRequest::WalkTo { x_m, .. } = &mut tampered[0].selected_action {
        *x_m += 1.0;
    }
    assert!(
        SimulationEngine::run_with_decision_replay_authenticated(&cfg, &tampered, &trusted)
            .is_err()
    );
}

#[test]
fn fallback_no_action_is_recorded_not_silent() {
    let mut cfg = load("m3b_exp002_malformed.toml");
    if let Some(nullwake_sim::config::AgentPolicyConfig::ExternalLlm { on_failure, .. }) =
        cfg.agents[0].policy.as_mut()
    {
        *on_failure = "fallback_no_action".into();
    }
    let r = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(r.decision_log.len(), 1);
    assert_eq!(r.decision_log[0].outcome, DecisionOutcomeKind::PolicyFailed);
    let inf = r.decision_log[0].inference.as_ref().unwrap();
    assert!(inf.fallback_used);
    assert_eq!(inf.validation_status, ValidationStatus::Rejected);
    assert!(r.action_events.is_empty());
    assert_eq!(r.agents[0].final_state.position, Position2::new(10.0, 10.0));
}
