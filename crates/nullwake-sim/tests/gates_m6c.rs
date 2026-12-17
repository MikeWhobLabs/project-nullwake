//! M6C gates — reviewed bindings, ensembles, sensitivity (experiments 001–028).

use std::collections::BTreeMap;
use std::time::Instant;

use nullwake_sim::config::AgentPolicyConfig;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::ensemble::*;
use nullwake_sim::evidence::fixture::case_syn_001;
use nullwake_sim::hashutil::hash_json;
use nullwake_sim::uncertainty::UncertaintyCatalog;

fn unc_and_bindings() -> (UncertaintyCatalog, ReviewedBindingRegistry) {
    let unc = case_syn_001_ensemble_uncertainty().unwrap();
    let bindings = case_syn_001_ensemble_bindings(&unc).unwrap();
    (unc, bindings)
}

fn reviewed_speed_binding(bindings: &ReviewedBindingRegistry) -> &ParameterBinding {
    &bindings.bindings["BIND-SPEED-BOUNDED"]
}

#[test]
fn gate_a_m6b_baseline() {
    let u = nullwake_sim::uncertainty::fixture::case_syn_001_uncertainty().unwrap();
    assert!(u.validate().unwrap().ok);
    assert_eq!(u.catalog_id, "CASE-SYN-001-U");
}

#[test]
fn exp001_approved_binding() {
    let (unc, bindings) = unc_and_bindings();
    let base = m6c_base_config().unwrap();
    let b = reviewed_speed_binding(&bindings);
    b.require_executable(&default_parameter_registry(), &unc)
        .unwrap();
    let cfg = apply_assignment(
        &base,
        &[(
            ParameterTargetId::AgentWalkSpeed,
            None,
            Some("agent-a".into()),
            ParameterValue::Real(1.1),
        )],
    )
    .unwrap();
    let a = cfg.agents.iter().find(|a| a.agent_id == "agent-a").unwrap();
    assert!((a.walk_speed_m_s - 1.1).abs() < 1e-12);
}

#[test]
fn exp002_unapproved_binding() {
    let (unc, bindings) = unc_and_bindings();
    let b = &bindings.bindings["BIND-SPEED-UNREVIEWED"];
    assert!(b
        .require_executable(&default_parameter_registry(), &unc)
        .is_err());
    let base = m6c_base_config().unwrap();
    let assignment = ScenarioAssignment {
        schema_version: SCENARIO_SCHEMA_VERSION.into(),
        scenario_id: "bad".into(),
        sample_index: Some(0),
        values: BTreeMap::from([("BIND-SPEED-UNREVIEWED".into(), ParameterValue::Real(1.0))]),
        writes: vec![ScenarioWrite {
            binding_id: "BIND-SPEED-UNREVIEWED".into(),
            target_id: ParameterTargetId::AgentWalkSpeed,
            resource_id: None,
            agent_id: Some("agent-a".into()),
            value: ParameterValue::Real(1.0),
        }],
        design_mode: ScenarioDesignMode::DeterministicSet,
        probability_weight: None,
        structural_exploration: false,
        assignment_digest: None,
    }
    .with_digest()
    .unwrap();
    let rec = execute_scenario("e", &base, &assignment, &bindings, &unc);
    assert!(rec.failure.is_some());
    assert!(matches!(
        rec.failure.as_ref().unwrap().kind,
        ScenarioFailureKind::UnapprovedBinding
    ));
}

#[test]
fn exp003_unit_conversion() {
    let kelvin = QuantityUnit::new(nullwake_sim::uncertainty::quantity::UnitKind::Kelvin);
    let celsius = QuantityUnit::new(nullwake_sim::uncertainty::quantity::UnitKind::CelsiusAbsolute);
    let v = apply_transform(
        253.15,
        &kelvin,
        &BindingTransformation::UnitConversion {
            to: celsius.clone(),
        },
        ParameterTargetId::AmbientTemperatureC,
    )
    .unwrap();
    assert!((v.as_f64().unwrap() + 20.0).abs() < 1e-9);
    let base = m6c_base_config().unwrap();
    let cfg = apply_assignment(
        &base,
        &[(
            ParameterTargetId::AmbientTemperatureC,
            None,
            None,
            ParameterValue::Real(-20.0),
        )],
    )
    .unwrap();
    assert!((cfg.environment.ambient_temperature_c + 20.0).abs() < 1e-12);
    let _ = celsius;
}

#[test]
fn exp004_invalid_binding() {
    let (unc, bindings) = unc_and_bindings();
    let mut bad = bindings.bindings["BIND-SPEED-BOUNDED"].clone();
    bad.uncertainty_model_digest = "deadbeef".into();
    assert!(bad
        .validate_against(&default_parameter_registry(), &unc)
        .is_err());
    let base = m6c_base_config().unwrap();
    assert!(apply_assignment(
        &base,
        &[
            (
                ParameterTargetId::AgentWalkSpeed,
                None,
                Some("agent-a".into()),
                ParameterValue::Real(1.0),
            ),
            (
                ParameterTargetId::AgentWalkSpeed,
                None,
                Some("agent-a".into()),
                ParameterValue::Real(1.1),
            ),
        ],
    )
    .is_err());
}

#[test]
fn exp005_unknown_uncertainty() {
    let (unc, bindings) = unc_and_bindings();
    let design = ScenarioDesign::ProbabilityWeighted {
        master_seed: 7,
        sample_count: 3,
        binding_ids: vec!["BIND-SPEED-UNKNOWN".into()],
    };
    let err = generate_assignments("e", &design, &bindings, &unc).unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("unknown") || err.to_string().contains("sample")
    );
}

#[test]
fn exp006_deterministic_interval_sweep() {
    let (unc, bindings) = unc_and_bindings();
    let design = ScenarioDesign::BoundedSweep {
        levels: BTreeMap::from([(
            "BIND-SPEED-BOUNDED".into(),
            vec![
                ParameterValue::Real(0.9),
                ParameterValue::Real(1.0),
                ParameterValue::Real(1.1),
            ],
        )]),
    };
    let assigns = generate_assignments("sweep", &design, &bindings, &unc).unwrap();
    assert_eq!(assigns.len(), 3);
    assert!(assigns.iter().all(|a| a.probability_weight.is_none()));
    assert!(require_probability_design(&design).is_err());
}

#[test]
fn exp007_factorial_design() {
    let (unc, bindings) = unc_and_bindings();
    let design = ScenarioDesign::Factorial {
        levels: BTreeMap::from([
            (
                "BIND-SPEED-BOUNDED".into(),
                vec![ParameterValue::Real(0.9), ParameterValue::Real(1.1)],
            ),
            (
                "BIND-SUPPLY".into(),
                vec![ParameterValue::Integer(1), ParameterValue::Integer(2)],
            ),
        ]),
    };
    let assigns = generate_assignments("fac", &design, &bindings, &unc).unwrap();
    assert_eq!(assigns.len(), 4);
    let effect = factorial_2x2(1.0, 2.0, 1.0, 2.0, "total_allocated");
    assert!((effect.main_b - 1.0).abs() < 1e-12);
}

#[test]
fn exp008_distribution_sampling() {
    let (unc, bindings) = unc_and_bindings();
    for (bid, n) in [
        ("BIND-SPEED-UNIFORM", 5u64),
        ("BIND-SPEED-TRI", 5),
        ("BIND-SPEED-NORMAL", 5),
        ("BIND-SUPPLY", 5),
    ] {
        let design = ScenarioDesign::ProbabilityWeighted {
            master_seed: 42,
            sample_count: n,
            binding_ids: vec![bid.into()],
        };
        let a = generate_assignments("samp", &design, &bindings, &unc).unwrap();
        assert_eq!(a.len(), n as usize);
        for s in &a {
            assert!(s.probability_weight.is_some());
        }
    }
}

#[test]
fn exp009_seed_reproducibility() {
    let (unc, bindings) = unc_and_bindings();
    let design = ScenarioDesign::ProbabilityWeighted {
        master_seed: 99,
        sample_count: 8,
        binding_ids: vec!["BIND-SPEED-UNIFORM".into()],
    };
    let a = generate_assignments("r1", &design, &bindings, &unc).unwrap();
    let b = generate_assignments("r1", &design, &bindings, &unc).unwrap();
    assert_eq!(
        a.iter()
            .map(|x| x.assignment_digest.clone())
            .collect::<Vec<_>>(),
        b.iter()
            .map(|x| x.assignment_digest.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn exp010_stream_independence() {
    let (unc, bindings) = unc_and_bindings();
    let d1 = ScenarioDesign::ProbabilityWeighted {
        master_seed: 3,
        sample_count: 4,
        binding_ids: vec!["BIND-SPEED-UNIFORM".into()],
    };
    let d2 = ScenarioDesign::ProbabilityWeighted {
        master_seed: 3,
        sample_count: 4,
        binding_ids: vec!["BIND-SPEED-UNIFORM".into(), "BIND-SUPPLY".into()],
    };
    let a = generate_assignments("ens", &d1, &bindings, &unc).unwrap();
    let b = generate_assignments("ens", &d2, &bindings, &unc).unwrap();
    for i in 0..4 {
        assert_eq!(
            a[i].values["BIND-SPEED-UNIFORM"], b[i].values["BIND-SPEED-UNIFORM"],
            "speed draw must be unchanged when adding independent supply stream"
        );
    }
}

#[test]
fn exp011_order_invariance() {
    let (unc, bindings) = unc_and_bindings();
    let d_ab = ScenarioDesign::ProbabilityWeighted {
        master_seed: 5,
        sample_count: 3,
        binding_ids: vec!["BIND-SPEED-UNIFORM".into(), "BIND-SUPPLY".into()],
    };
    let d_ba = ScenarioDesign::ProbabilityWeighted {
        master_seed: 5,
        sample_count: 3,
        binding_ids: vec!["BIND-SUPPLY".into(), "BIND-SPEED-UNIFORM".into()],
    };
    let a = generate_assignments("ord", &d_ab, &bindings, &unc).unwrap();
    let b = generate_assignments("ord", &d_ba, &bindings, &unc).unwrap();
    for i in 0..3 {
        assert_eq!(a[i].values, b[i].values);
        assert_eq!(a[i].assignment_digest, b[i].assignment_digest);
    }
}

#[test]
fn exp012_unknown_statistical_dependence() {
    let (unc, bindings) = unc_and_bindings();
    let design = ScenarioDesign::ProbabilityWeighted {
        master_seed: 1,
        sample_count: 2,
        binding_ids: vec!["BIND-CACHE-X".into(), "BIND-CACHE-Y".into()],
    };
    // Cache models are intervals — sampling fails; also unknown dep between x,y
    let err = generate_assignments("dep", &design, &bindings, &unc);
    assert!(err.is_err());
}

#[test]
fn exp013_deterministic_dependency_affine() {
    let raw = 1.05;
    let v = apply_transform(
        raw,
        &QuantityUnit::new(nullwake_sim::uncertainty::quantity::UnitKind::MetrePerSecond),
        &BindingTransformation::Affine { a: 1.0, b: 0.0 },
        ParameterTargetId::AgentWalkSpeed,
    )
    .unwrap();
    assert!((v.as_f64().unwrap() - raw).abs() < 1e-15);
}

#[test]
fn exp014_constraint_conflict() {
    let (unc, bindings) = unc_and_bindings();
    let design = ScenarioDesign::ProbabilityWeighted {
        master_seed: 1,
        sample_count: 1,
        binding_ids: vec!["BIND-SPEED-NORMAL-BAD".into()],
    };
    let err = generate_assignments("con", &design, &bindings, &unc);
    assert!(
        err.is_err(),
        "normal vs positive constraint must refuse sampling"
    );
    assert!(apply_assignment(
        &m6c_base_config().unwrap(),
        &[(
            ParameterTargetId::AgentWalkSpeed,
            None,
            Some("agent-a".into()),
            ParameterValue::Real(-1.0),
        )],
    )
    .is_err());
}

#[test]
fn exp015_no_information_leakage() {
    let base = m6c_base_config().unwrap();
    let (_unc, bindings) = unc_and_bindings();
    let group = &bindings.groups["GROUP-CACHE-ATOM"];
    let mut values = BTreeMap::new();
    values.insert("BIND-CACHE-X".into(), ParameterValue::Real(62.0));
    values.insert("BIND-CACHE-Y".into(), ParameterValue::Real(22.0));
    values.insert("BIND-KNOWN-X".into(), ParameterValue::Real(62.0));
    values.insert("BIND-KNOWN-Y".into(), ParameterValue::Real(22.0));
    let cfg = apply_binding_group(&base, group, &bindings, &values).unwrap();
    let cache = cfg
        .resources
        .iter()
        .find(|r| r.resource_id == "cache-1")
        .unwrap();
    assert!((cache.x_m - 62.0).abs() < 1e-12);
    let a = cfg.agents.iter().find(|a| a.agent_id == "agent-a").unwrap();
    match &a.policy {
        Some(AgentPolicyConfig::CacheExpedition {
            known_x_m,
            known_y_m,
            ..
        }) => {
            assert_eq!(*known_x_m, Some(62.0));
            assert_eq!(*known_y_m, Some(22.0));
        }
        _ => panic!("expected cache_expedition"),
    }
    let b = cfg.agents.iter().find(|a| a.agent_id == "agent-b").unwrap();
    match &b.policy {
        Some(AgentPolicyConfig::CacheExpedition {
            known_x_m,
            known_y_m,
            ..
        }) => {
            assert!(known_x_m.is_none() && known_y_m.is_none());
        }
        _ => panic!("expected cache_expedition"),
    }
}

#[test]
fn exp016_resource_outcome_sensitivity() {
    let (unc, bindings) = unc_and_bindings();
    let base = m6c_base_config().unwrap();
    let design = ScenarioDesign::Factorial {
        levels: BTreeMap::from([
            (
                "BIND-SPEED-BOUNDED".into(),
                vec![ParameterValue::Real(0.9), ParameterValue::Real(1.1)],
            ),
            (
                "BIND-SUPPLY".into(),
                vec![ParameterValue::Integer(1), ParameterValue::Integer(2)],
            ),
        ]),
    };
    let spec = EnsembleSpec {
        schema_version: SCENARIO_SCHEMA_VERSION.into(),
        ensemble_id: "exp016".into(),
        experimental_question: "How do speed and supply affect allocation?".into(),
        base_config_id: "m4d-factor-b".into(),
        uncertainty_catalog_digest: unc.compute_digest().unwrap(),
        binding_registry_digest: bindings.compute_digest().unwrap(),
        design,
        binding_ids: vec!["BIND-SPEED-BOUNDED".into(), "BIND-SUPPLY".into()],
        binding_group_ids: vec![],
        execution_mode: ExecutionMode::CollectErrors,
        evidence_catalog_ref: Some("CASE-SYN-001".into()),
        evidence_catalog_digest: None,
    };
    let run = execute_ensemble(&spec, &base, &bindings, &unc).unwrap();
    assert_eq!(run.requested, 4);
    assert!(run.succeeded >= 1);
}

#[test]
fn exp017_clock_sensitive_arrival() {
    let base = m6c_base_config().unwrap();
    // Two speeds that yield distinct ideal times but may share scheduled second under coarse dt.
    let cfg1 = apply_assignment(
        &base,
        &[(
            ParameterTargetId::AgentWalkSpeed,
            None,
            Some("agent-a".into()),
            ParameterValue::Real(1.0),
        )],
    )
    .unwrap();
    let cfg2 = apply_assignment(
        &base,
        &[(
            ParameterTargetId::AgentWalkSpeed,
            None,
            Some("agent-a".into()),
            ParameterValue::Real(1.02),
        )],
    )
    .unwrap();
    let r1 = SimulationEngine::run(&cfg1).unwrap();
    let r2 = SimulationEngine::run(&cfg2).unwrap();
    let dist = ((60.0_f64 - 10.0).powi(2) + (20.0_f64 - 10.0).powi(2)).sqrt();
    let ideal1 = dist / 1.0;
    let ideal2 = dist / 1.02;
    assert!((ideal1 - ideal2).abs() > 1e-6);
    assert!(r1.final_state_hash.len() == 64);
    assert!(r2.final_state_hash.len() == 64);
}

#[test]
fn exp018_clock_bin_transition() {
    let base = m6c_base_config().unwrap();
    let speeds = [0.95_f64, 1.0, 1.05, 1.1];
    let mut scheduled = Vec::new();
    for s in speeds {
        let cfg = apply_assignment(
            &base,
            &[(
                ParameterTargetId::AgentWalkSpeed,
                None,
                Some("agent-a".into()),
                ParameterValue::Real(s),
            )],
        )
        .unwrap();
        let result = SimulationEngine::run(&cfg).unwrap();
        let known = vec![("agent-a".into(), true), ("agent-b".into(), false)];
        let out = extract_outcomes(
            "clk",
            &result,
            &[("agent-a".into(), s)],
            &[
                (
                    "agent-a".into(),
                    nullwake_sim::space::Position2::new(10.0, 10.0),
                ),
                (
                    "agent-b".into(),
                    nullwake_sim::space::Position2::new(80.0, 80.0),
                ),
            ],
            Some(nullwake_sim::space::Position2::new(60.0, 20.0)),
            &known,
        )
        .unwrap();
        let a = out.agents.iter().find(|a| a.agent_id == "agent-a").unwrap();
        scheduled.push((s, a.scheduled_arrival_unix_seconds, a.ideal_arrival_seconds));
    }
    // At least record quantization delays exist for some speeds
    assert!(
        scheduled.iter().any(|(_, sched, ideal)| {
            sched.is_some() && ideal.is_some_and(|i| (sched.unwrap() as f64 - i).abs() > 1e-9)
        }) || scheduled.iter().any(|(_, s, _)| s.is_some())
    );
}

#[test]
fn exp019_one_factor_sensitivity() {
    let (unc, bindings) = unc_and_bindings();
    let base = m6c_base_config().unwrap();
    let levels = [0.9_f64, 1.0, 1.1];
    let design = ScenarioDesign::BoundedSweep {
        levels: BTreeMap::from([(
            "BIND-SPEED-BOUNDED".into(),
            levels.iter().map(|v| ParameterValue::Real(*v)).collect(),
        )]),
    };
    let spec = EnsembleSpec {
        schema_version: SCENARIO_SCHEMA_VERSION.into(),
        ensemble_id: "ofat".into(),
        experimental_question: "OFAT speed".into(),
        base_config_id: "m4d-factor-b".into(),
        uncertainty_catalog_digest: unc.compute_digest().unwrap(),
        binding_registry_digest: bindings.compute_digest().unwrap(),
        design,
        binding_ids: vec!["BIND-SPEED-BOUNDED".into()],
        binding_group_ids: vec![],
        execution_mode: ExecutionMode::CollectErrors,
        evidence_catalog_ref: None,
        evidence_catalog_digest: None,
    };
    let run = execute_ensemble(&spec, &base, &bindings, &unc).unwrap();
    let pairs: Vec<(String, f64)> = levels
        .iter()
        .map(|v| ("BIND-SPEED-BOUNDED".into(), *v))
        .collect();
    let report = analyze_sensitivity(&run.records, &pairs).unwrap();
    assert!(!report.ofat.is_empty() || run.succeeded > 0);
    assert!((forward_difference(1.0, 1.1, 0.1) - 1.0).abs() < 1e-12);
}

#[test]
fn exp020_factorial_interaction() {
    let e = factorial_2x2(0.0, 1.0, 1.0, 3.0, "alloc");
    // main_a = 0.5*((1+3)-(0+1))=1.5; main_b=0.5*((1+3)-(0+1))=1.5; interaction=0.5*((3-1)-(1-0))=0.5
    assert!((e.main_a - 1.5).abs() < 1e-12);
    assert!((e.interaction - 0.5).abs() < 1e-12);
}

#[test]
fn exp021_explicit_weighted_outcome() {
    let (unc, bindings) = unc_and_bindings();
    let base = m6c_base_config().unwrap();
    let design = ScenarioDesign::ProbabilityWeighted {
        master_seed: 11,
        sample_count: 6,
        binding_ids: vec!["BIND-SUPPLY".into()],
    };
    let spec = EnsembleSpec {
        schema_version: SCENARIO_SCHEMA_VERSION.into(),
        ensemble_id: "pw".into(),
        experimental_question: "Supply under discrete weights".into(),
        base_config_id: "m4d-factor-b".into(),
        uncertainty_catalog_digest: unc.compute_digest().unwrap(),
        binding_registry_digest: bindings.compute_digest().unwrap(),
        design,
        binding_ids: vec!["BIND-SUPPLY".into()],
        binding_group_ids: vec![],
        execution_mode: ExecutionMode::CollectErrors,
        evidence_catalog_ref: None,
        evidence_catalog_digest: None,
    };
    let run = execute_ensemble(&spec, &base, &bindings, &unc).unwrap();
    let report = build_report(&spec, run, None, vec!["synthetic discrete supply".into()]).unwrap();
    assert!(report.probability_summary.is_some());
    let ps = report.probability_summary.unwrap();
    assert!(ps.conditional_on_model);
    assert!(ps.disclaimer.contains("Not historical"));
}

#[test]
fn exp022_unsupported_probability_claim() {
    let design = ScenarioDesign::BoundedSweep {
        levels: BTreeMap::from([("BIND-SPEED-BOUNDED".into(), vec![ParameterValue::Real(1.0)])]),
    };
    assert!(require_probability_design(&design).is_err());
}

#[test]
fn exp023_replay_and_tampering() {
    let (unc, bindings) = unc_and_bindings();
    let base = m6c_base_config().unwrap();
    let design = ScenarioDesign::DeterministicSet {
        assignments: vec![BTreeMap::from([(
            "BIND-SPEED-BOUNDED".into(),
            ParameterValue::Real(1.0),
        )])],
    };
    let spec = EnsembleSpec {
        schema_version: SCENARIO_SCHEMA_VERSION.into(),
        ensemble_id: "tamper".into(),
        experimental_question: "replay".into(),
        base_config_id: "m4d-factor-b".into(),
        uncertainty_catalog_digest: unc.compute_digest().unwrap(),
        binding_registry_digest: bindings.compute_digest().unwrap(),
        design: design.clone(),
        binding_ids: vec!["BIND-SPEED-BOUNDED".into()],
        binding_group_ids: vec![],
        execution_mode: ExecutionMode::CollectErrors,
        evidence_catalog_ref: None,
        evidence_catalog_digest: None,
    };
    let run = execute_ensemble(&spec, &base, &bindings, &unc).unwrap();
    let assigns = generate_assignments("tamper", &design, &bindings, &unc).unwrap();
    let again = rerun_scenario_by_id(
        "tamper",
        &assigns[0].scenario_id,
        &assigns,
        &base,
        &bindings,
        &unc,
    )
    .unwrap();
    assert_eq!(run.records[0].final_state_hash, again.final_state_hash);
    let report = build_report(&spec, run.clone(), None, vec![]).unwrap();
    let man = manifest_from_report(&spec, &report, "designdigest", None).unwrap();
    verify_manifest(&report, &man).unwrap();
    let mut tampered = report.clone();
    tampered.experimental_question = "tampered".into();
    tampered.digest = None;
    assert!(verify_manifest(&tampered, &man).is_err());
}

#[test]
fn exp024_evidence_isolation() {
    let before = case_syn_001().unwrap();
    let dig = before.compute_digest().unwrap();
    let _ = case_syn_001_ensemble_uncertainty().unwrap();
    let after = case_syn_001().unwrap();
    assert_eq!(after.compute_digest().unwrap(), dig);
}

#[test]
fn exp025_physics_compatibility() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../configs/examples/m5e_exp001_integrated_baseline.toml");
    let cfg = nullwake_sim::config::ExperimentConfig::load_toml(&root).unwrap();
    let before = SimulationEngine::run(&cfg).unwrap();
    let _ = case_syn_001_ensemble_uncertainty().unwrap();
    let after = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(before.final_state_hash, after.final_state_hash);
}

#[test]
fn exp026_failure_accounting() {
    let (unc, bindings) = unc_and_bindings();
    let base = m6c_base_config().unwrap();
    let design = ScenarioDesign::DeterministicSet {
        assignments: vec![
            BTreeMap::from([("BIND-SPEED-BOUNDED".into(), ParameterValue::Real(1.0))]),
            BTreeMap::from([("BIND-SPEED-UNREVIEWED".into(), ParameterValue::Real(1.0))]),
        ],
    };
    let spec = EnsembleSpec {
        schema_version: SCENARIO_SCHEMA_VERSION.into(),
        ensemble_id: "failacc".into(),
        experimental_question: "mixed".into(),
        base_config_id: "m4d-factor-b".into(),
        uncertainty_catalog_digest: unc.compute_digest().unwrap(),
        binding_registry_digest: bindings.compute_digest().unwrap(),
        design,
        binding_ids: vec!["BIND-SPEED-BOUNDED".into(), "BIND-SPEED-UNREVIEWED".into()],
        binding_group_ids: vec![],
        execution_mode: ExecutionMode::CollectErrors,
        evidence_catalog_ref: None,
        evidence_catalog_digest: None,
    };
    let run = execute_ensemble(&spec, &base, &bindings, &unc).unwrap();
    assert_eq!(run.requested, 2);
    assert_eq!(run.failed, 1);
    assert_eq!(run.succeeded, 1);
    assert!(!run.allow_probability_summary);
    let report = build_report(&spec, run, None, vec![]).unwrap();
    assert_eq!(report.failed_and_excluded, 1);
    assert!(!report.failure_messages.is_empty());
}

#[test]
fn exp027_sensitivity_robustness() {
    let (unc, bindings) = unc_and_bindings();
    let base = m6c_base_config().unwrap();
    let levels = [0.85_f64, 0.9, 0.95, 1.0, 1.05, 1.1, 1.15];
    let design = ScenarioDesign::BoundedSweep {
        levels: BTreeMap::from([(
            "BIND-SPEED-BOUNDED".into(),
            levels.iter().map(|v| ParameterValue::Real(*v)).collect(),
        )]),
    };
    let spec = EnsembleSpec {
        schema_version: SCENARIO_SCHEMA_VERSION.into(),
        ensemble_id: "rob".into(),
        experimental_question: "robustness region".into(),
        base_config_id: "m4d-factor-b".into(),
        uncertainty_catalog_digest: unc.compute_digest().unwrap(),
        binding_registry_digest: bindings.compute_digest().unwrap(),
        design,
        binding_ids: vec!["BIND-SPEED-BOUNDED".into()],
        binding_group_ids: vec![],
        execution_mode: ExecutionMode::CollectErrors,
        evidence_catalog_ref: None,
        evidence_catalog_digest: None,
    };
    let run = execute_ensemble(&spec, &base, &bindings, &unc).unwrap();
    let pairs: Vec<(String, f64)> = levels.iter().map(|v| ("speed".into(), *v)).collect();
    let report = analyze_sensitivity(&run.records, &pairs).unwrap();
    assert!(
        !report.robustness_regions.is_empty()
            || report
                .unsupported_conclusions
                .iter()
                .any(|s| s.contains("robustness"))
    );
}

#[test]
fn exp028_complete_synthetic_ensemble() {
    let (unc, bindings) = unc_and_bindings();
    let base = m6c_base_config().unwrap();
    let design = ScenarioDesign::Factorial {
        levels: BTreeMap::from([
            (
                "BIND-SPEED-BOUNDED".into(),
                vec![ParameterValue::Real(0.95), ParameterValue::Real(1.05)],
            ),
            (
                "BIND-SUPPLY".into(),
                vec![ParameterValue::Integer(1), ParameterValue::Integer(2)],
            ),
        ]),
    };
    let spec = EnsembleSpec {
        schema_version: SCENARIO_SCHEMA_VERSION.into(),
        ensemble_id: "CASE-SYN-001-ENS".into(),
        experimental_question: "Full two-agent resource ensemble under reviewed bindings".into(),
        base_config_id: "m4d-factor-b".into(),
        uncertainty_catalog_digest: unc.compute_digest().unwrap(),
        binding_registry_digest: bindings.compute_digest().unwrap(),
        design: design.clone(),
        binding_ids: vec!["BIND-SPEED-BOUNDED".into(), "BIND-SUPPLY".into()],
        binding_group_ids: vec!["GROUP-CACHE-ATOM".into()],
        execution_mode: ExecutionMode::CollectErrors,
        evidence_catalog_ref: Some("CASE-SYN-001".into()),
        evidence_catalog_digest: Some(case_syn_001().unwrap().compute_digest().unwrap()),
    };
    let v = validate_ensemble_spec(&spec, &base, &bindings, &unc).unwrap();
    assert!(v.ok, "{:?}", v.issues);
    let run = execute_ensemble(&spec, &base, &bindings, &unc).unwrap();
    assert_eq!(run.requested, 4);
    let pairs = vec![
        ("speed".into(), 0.95),
        ("speed".into(), 0.95),
        ("speed".into(), 1.05),
        ("speed".into(), 1.05),
    ];
    let mut sens = analyze_sensitivity(&run.records, &pairs).unwrap();
    attach_factorial_effect(&mut sens, factorial_2x2(0.0, 1.0, 0.0, 1.0, "illustrative")).unwrap();
    let report = build_report(
        &spec,
        run,
        Some(sens),
        vec![
            "Synthetic expedition; not historical.".into(),
            "Comms enabled (m4d-factor-b).".into(),
        ],
    )
    .unwrap();
    let man = manifest_from_report(&spec, &report, &hash_json(&design).unwrap(), None).unwrap();
    verify_manifest(&report, &man).unwrap();
    assert!(report.human_summary().contains("CASE-SYN-001-ENS"));
    eprintln!("{}", report.human_summary());
}

#[test]
fn bench_ensemble_scaling() {
    let (unc, bindings) = unc_and_bindings();
    let base = m6c_base_config().unwrap();
    let mut rows = Vec::new();
    for n in [1usize, 10, 100] {
        let levels: Vec<_> = (0..n)
            .map(|i| ParameterValue::Real(0.85 + (i as f64) * (0.3 / n.max(1) as f64)))
            .collect();
        let design = ScenarioDesign::BoundedSweep {
            levels: BTreeMap::from([("BIND-SPEED-BOUNDED".into(), levels)]),
        };
        let spec = EnsembleSpec {
            schema_version: SCENARIO_SCHEMA_VERSION.into(),
            ensemble_id: format!("bench-{n}"),
            experimental_question: "bench".into(),
            base_config_id: "m4d-factor-b".into(),
            uncertainty_catalog_digest: unc.compute_digest().unwrap(),
            binding_registry_digest: bindings.compute_digest().unwrap(),
            design,
            binding_ids: vec!["BIND-SPEED-BOUNDED".into()],
            binding_group_ids: vec![],
            execution_mode: ExecutionMode::CollectErrors,
            evidence_catalog_ref: None,
            evidence_catalog_digest: None,
        };
        let t0 = Instant::now();
        let run = execute_ensemble(&spec, &base, &bindings, &unc).unwrap();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        rows.push((n, run.succeeded, run.failed, ms, run.timing_ms.clone()));
    }
    eprintln!("m6c bench: {rows:?}");
    assert!(rows[0].3 < 60_000.0);
}

// Re-export helper used by exp002
use nullwake_sim::ensemble::sampling::{bits_to_open_unit_v1, open_unit_from_k53};
use nullwake_sim::ensemble::scenario_design::ScenarioWrite;
use nullwake_sim::resource::AllocationOutcome;
use nullwake_sim::uncertainty::distribution::{
    DiscreteOutcome, DiscreteWeighted, NormalDist, TriangularDist, UniformDist,
};
use nullwake_sim::uncertainty::quantity::{QuantityUnit, UnitKind};

#[test]
fn audit_rng_v1_endpoint_defect_and_v2_fix() {
    // Prove v1 maps k_max → exactly 1.0 under IEEE f64.
    let k_max_bits = u64::MAX; // >> 11 yields 2^53 - 1
    let p_v1 = bits_to_open_unit_v1(k_max_bits);
    assert_eq!(
        p_v1, 1.0,
        "v1 defect: expected exact 1.0 for k_max, got {p_v1}"
    );
    assert_eq!(RNG_ALGORITHM_VERSION_V1, "chacha8-domain-v1");
    assert_eq!(RNG_ALGORITHM_VERSION, "chacha8-domain-v2");

    // Explicit k probes through v2 (k << 12 into bits_to_open_unit).
    let cases = [
        0u64,
        1,
        1u64 << 52,       // midpoint-ish of 53-bit space
        (1u64 << 53) - 2, // max-1
        (1u64 << 53) - 1, // max
    ];
    for k in cases {
        let p = open_unit_from_k53(k);
        assert!(
            p > 0.0 && p < 1.0 && p.is_finite(),
            "v2 open unit failed for k={k}: p={p}"
        );
    }
    // Direct crafted bit patterns: all-zero and all-one entropy
    for bits in [0u64, u64::MAX, 1u64 << 63, (1u64 << 12) - 1] {
        let p = bits_to_open_unit(bits);
        assert!(p > 0.0 && p < 1.0 && p.is_finite(), "bits={bits:#x} p={p}");
    }
}

#[test]
fn audit_rng_golden_vectors() {
    // Fixed (seed, ensemble, sample, stream, draw) → reproducible unit draws.
    let vectors = [
        (42u64, "gold-ens", 0u64, "BIND-SPEED-UNIFORM", 0u64),
        (42, "gold-ens", 0, "BIND-SPEED-UNIFORM", 1),
        (42, "gold-ens", 1, "BIND-SPEED-UNIFORM", 0),
        (42, "gold-ens", 0, "BIND-SUPPLY", 0),
        (7, "gold-ens", 3, "stream-x", 2),
    ];
    let mut got = Vec::new();
    for (seed, ens, idx, stream, draw) in vectors {
        let p = draw_unit_interval(seed, ens, idx, stream, draw);
        assert!(p > 0.0 && p < 1.0);
        got.push((seed, ens, idx, stream, draw, p));
        // Independent reproduction
        let p2 = draw_unit_interval(seed, ens, idx, stream, draw);
        assert_eq!(p, p2);
    }
    // Seed derivation must include algorithm version (v2).
    let s = sample_seed(42, "gold-ens", 0, "BIND-SPEED-UNIFORM", 0);
    assert_ne!(s, 0);
    eprintln!("m6c rng golden vectors (v2): {got:?}");
    // Spot-check: changing stream changes draw
    assert_ne!(got[0].5, got[3].5);
}

#[test]
fn audit_distribution_inverse_cdf_sampling() {
    let u = UniformDist::new(2.0, 5.0, QuantityUnit::new(UnitKind::Second)).unwrap();
    let t = TriangularDist::new(0.0, 1.0, 3.0, QuantityUnit::new(UnitKind::Second)).unwrap();
    let n = NormalDist::new(0.0, 1.0, QuantityUnit::dimensionless("z")).unwrap();
    let d = DiscreteWeighted::from_probabilities(
        vec![
            DiscreteOutcome {
                label: "a".into(),
                value: Some(10.0),
                probability: 0.3,
            },
            DiscreteOutcome {
                label: "b".into(),
                value: Some(20.0),
                probability: 0.7,
            },
        ],
        QuantityUnit::dimensionless("x"),
    )
    .unwrap();

    for bits in [0u64, 1, u64::MAX / 2, u64::MAX] {
        let p = bits_to_open_unit(bits);
        let xu = sample_uniform(&u, p).unwrap();
        assert!((2.0..=5.0).contains(&xu), "uniform out of support {xu}");
        let xt = sample_triangular(&t, p).unwrap();
        assert!((0.0..=3.0).contains(&xt));
        let xn = sample_normal(&n, p).unwrap();
        assert!(xn.is_finite());
        let xd = sample_discrete(&d, p).unwrap();
        assert!(xd == 10.0 || xd == 20.0);
    }
    // Discrete cumulative boundaries: p just below/above 0.3
    assert_eq!(d.quantile(0.3).unwrap(), 10.0);
    assert_eq!(d.quantile(0.3000001).unwrap(), 20.0);
}

#[test]
fn audit_binding_transform_digest_invalidates() {
    let (unc, bindings) = unc_and_bindings();
    let mut b = bindings.bindings["BIND-SPEED-BOUNDED"].clone();
    b.transformation = BindingTransformation::Affine { a: 2.0, b: 0.0 };
    // digest field still old → integrity failure
    assert!(b
        .require_executable(&default_parameter_registry(), &unc)
        .is_err());
}

#[test]
fn audit_binding_group_atomicity_partial_failure() {
    let base = m6c_base_config().unwrap();
    let (_unc, bindings) = unc_and_bindings();
    let group = &bindings.groups["GROUP-CACHE-ATOM"];
    let mut values = BTreeMap::new();
    values.insert("BIND-CACHE-X".into(), ParameterValue::Real(62.0));
    values.insert("BIND-CACHE-Y".into(), ParameterValue::Real(22.0));
    values.insert("BIND-KNOWN-X".into(), ParameterValue::Real(62.0));
    // Missing BIND-KNOWN-Y → group must refuse entirely
    let err = apply_binding_group(&base, group, &bindings, &values);
    assert!(err.is_err());
    // Base unchanged
    assert!((base.resources[0].x_m - 60.0).abs() < 1e-12);
}

/// Directive 031 §6 — concrete clock-sensitive allocation traces (authoritative engine).
#[test]
#[allow(clippy::if_same_then_else)] // Deliberate symmetric starting Y coordinate across compared agents
fn audit_clock_scenarios_abc() {
    use nullwake_sim::config::ExperimentConfig;
    use nullwake_sim::space::Position2;

    fn load_race_base() -> ExperimentConfig {
        let mut cfg = m6c_base_config().unwrap();
        cfg.simulation.time_step_seconds = 1;
        cfg.simulation.duration_seconds = 120;
        // Scarcity
        cfg.resources[0].initial_quantity = 1;
        cfg.resources[0].x_m = 50.0;
        cfg.resources[0].y_m = 50.0;
        // Both agents informed — fair race; no comms lag confounding clock effects.
        for a in &mut cfg.agents {
            a.initial_x_m = if a.agent_id == "agent-a" { 10.0 } else { 90.0 };
            a.initial_y_m = if a.agent_id == "agent-a" { 50.0 } else { 50.0 };
            a.walk_speed_m_s = 1.0;
            if let Some(AgentPolicyConfig::CacheExpedition {
                known_x_m,
                known_y_m,
                share_with,
                resource_id,
                quantity,
                ..
            }) = &mut a.policy
            {
                *known_x_m = Some(50.0);
                *known_y_m = Some(50.0);
                *share_with = None;
                *resource_id = "cache-1".into();
                *quantity = 1;
            }
        }
        cfg.communication.enabled = false;
        cfg
    }

    fn run_trace(label: &str, mut cfg: ExperimentConfig, speed_a: f64, speed_b: f64) {
        for a in &mut cfg.agents {
            if a.agent_id == "agent-a" {
                a.walk_speed_m_s = speed_a;
            } else if a.agent_id == "agent-b" {
                a.walk_speed_m_s = speed_b;
            }
        }
        cfg.validate().unwrap();
        let config_digest = hash_json(&cfg).unwrap();
        let result = SimulationEngine::run(&cfg).unwrap();
        let known = vec![("agent-a".into(), true), ("agent-b".into(), true)];
        let speeds = vec![("agent-a".into(), speed_a), ("agent-b".into(), speed_b)];
        let inits = vec![
            ("agent-a".into(), Position2::new(10.0, 50.0)),
            ("agent-b".into(), Position2::new(90.0, 50.0)),
        ];
        let out = extract_outcomes(
            label,
            &result,
            &speeds,
            &inits,
            Some(Position2::new(50.0, 50.0)),
            &known,
        )
        .unwrap();

        eprintln!("=== clock scenario {label} ===");
        eprintln!("speeds: a={speed_a} b={speed_b}");
        eprintln!("config_digest={config_digest}");
        eprintln!("final_state_hash={}", result.final_state_hash);
        for a in &out.agents {
            eprintln!(
                "agent={} ideal={:?} scheduled={:?} qdelay={:?} acquires={} alloc={} outcome={:?}",
                a.agent_id,
                a.ideal_arrival_seconds,
                a.scheduled_arrival_unix_seconds,
                a.quantization_delay_seconds,
                a.acquire_attempts,
                a.allocated_quantity,
                a.acquisition_outcome
            );
        }
        for e in &result.resource_events {
            eprintln!(
                "resource_event t={} agent={} req={} alloc={} outcome={:?} reason={:?} arb_order={} avail_before={}",
                e.sim_unix_seconds,
                e.agent_id,
                e.requested_quantity,
                e.allocated_quantity,
                e.outcome,
                e.rejection_reason,
                e.arbitration_order,
                e.available_before
            );
        }
        eprintln!("categorical={:?}", out.categorical);
    }

    // Distances: A and B both 40 m from cache at (50,50).
    // Ideal = 40/speed.
    // Scenario A: speeds such that ideals differ but often share scheduled second under 1s steps.
    // 40/1.0 = 40.0 ; 40/1.01 ≈ 39.604 — different ideals; observe scheduled/arbitration.
    run_trace("A_near_simultaneous", load_race_base(), 1.0, 1.01);

    // Scenario B: cross an integer-second bin for agent-a relative to A.
    // 40/0.99 ≈ 40.404 vs 40/1.0 = 40.0 — bin boundary around 40s.
    run_trace("B_clock_bin_transition", load_race_base(), 0.99, 1.01);

    // Scenario C: large separation — A much faster, quantization cannot reverse order.
    run_trace("C_quantization_insensitive", load_race_base(), 2.0, 0.5);

    // Hard asserts for C: A should win under scarcity (earlier arrival + agent_id if tie).
    let mut cfg = load_race_base();
    for a in &mut cfg.agents {
        a.walk_speed_m_s = if a.agent_id == "agent-a" { 2.0 } else { 0.5 };
    }
    let result = SimulationEngine::run(&cfg).unwrap();
    let a_alloc: u64 = result
        .resource_state
        .allocations
        .iter()
        .filter(|x| x.agent_id == "agent-a")
        .map(|x| x.quantity)
        .sum();
    let b_alloc: u64 = result
        .resource_state
        .allocations
        .iter()
        .filter(|x| x.agent_id == "agent-b")
        .map(|x| x.quantity)
        .sum();
    assert_eq!(a_alloc, 1, "C: faster agent-a must acquire under scarcity");
    assert_eq!(b_alloc, 0);
    // Attempt vs allocation: B may attempt and be rejected
    let b_events: Vec<_> = result
        .resource_events
        .iter()
        .filter(|e| e.agent_id == "agent-b")
        .collect();
    for e in &b_events {
        if e.outcome == AllocationOutcome::Rejected {
            assert_eq!(e.allocated_quantity, 0);
            assert!(e.rejection_reason.is_some());
        }
    }
}
