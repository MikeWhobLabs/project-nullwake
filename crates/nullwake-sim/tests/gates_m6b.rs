//! M6B gates — quantitative uncertainty experiments 001–022.

use std::collections::BTreeMap;
use std::time::Instant;

use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::evidence::fixture::case_syn_001;
use nullwake_sim::uncertainty::catalog::UncertaintyCatalogManifest;
use nullwake_sim::uncertainty::classification::UncertaintyKind;
use nullwake_sim::uncertainty::constraint::ConstraintEval;
use nullwake_sim::uncertainty::dependency::{
    validate_correlation_matrix, DependencyDeclaration, DependencyKind, StatisticalRelation,
    DEPENDENCY_SCHEMA_VERSION,
};
use nullwake_sim::uncertainty::distribution::{
    standard_normal_cdf, standard_normal_quantile, trapezoid_integrate_pdf, DiscreteOutcome,
    DiscreteWeighted, DistributionSpec, NormalDist, TriangularDist, UniformDist, CDF_ROUNDTRIP_TOL,
    NORMAL_CDF_ABS_TOL, NORMAL_PDF_ABS_TOL, NORMAL_QUANTILE_ABS_TOL, PROB_TOL,
};
use nullwake_sim::uncertainty::fixture::case_syn_001_uncertainty;
use nullwake_sim::uncertainty::interval::{BoundEndpoint, BoundedInterval, IntervalOpResult};
use nullwake_sim::uncertainty::model::{
    UncertaintyModel, UncertaintyRepresentation, MODEL_SCHEMA_VERSION,
};
use nullwake_sim::uncertainty::quantity::{QuantityUnit, UnitKind};
use nullwake_sim::uncertainty::transform::{
    derive_from_models, variance_of_sum, AffineTransform, DerivedQuantityRequest, TransformResult,
    TRANSFORM_SCHEMA_VERSION,
};
use nullwake_sim::uncertainty::{UncertaintyCatalog, UNC_CATALOG_SCHEMA_VERSION};

#[test]
fn gate_a_m6a_baseline() {
    let cat = case_syn_001().unwrap();
    assert_eq!(cat.catalog_id, "CASE-SYN-001");
    assert!(cat.validate().unwrap().ok);
}

#[test]
fn exp001_unknown_versus_bounded() {
    let cat = case_syn_001_uncertainty().unwrap();
    let u = cat.models.get("UM-A-UNKNOWN-FAIL-TIME").unwrap();
    assert!(matches!(
        u.representation,
        UncertaintyRepresentation::Unknown { .. }
    ));
    assert!(!u.is_sampling_eligible());
    let b = cat.models.get("UM-B-BOUNDED-WINDOW").unwrap();
    assert!(matches!(
        b.representation,
        UncertaintyRepresentation::BoundedInterval { .. }
    ));
    // Unknown did not become an interval
    assert_ne!(
        std::mem::discriminant(&u.representation),
        std::mem::discriminant(&b.representation)
    );
}

#[test]
fn exp002_interval_operations() {
    let u = QuantityUnit::new(UnitKind::Metre);
    let a = BoundedInterval::closed(0.0, 10.0, u.clone()).unwrap();
    let b = BoundedInterval::closed(5.0, 15.0, u.clone()).unwrap();
    assert!(a.contains(5.0));
    assert!(!a.contains(10.0 + 1e-9) || a.contains(10.0));
    match a.intersection(&b).unwrap() {
        IntervalOpResult::Interval(i) => {
            assert!((i.lower - 5.0).abs() < 1e-12);
            assert!((i.upper - 10.0).abs() < 1e-12);
        }
        IntervalOpResult::Empty { .. } => panic!("expected overlap"),
    }
    let scaled = a.scale(-2.0).unwrap();
    assert!((scaled.lower + 20.0).abs() < 1e-12);
    assert!((scaled.upper).abs() < 1e-12);
    assert!(BoundedInterval::new(
        1.0,
        0.0,
        BoundEndpoint::Closed,
        BoundEndpoint::Closed,
        u,
        None,
        None
    )
    .is_err());
}

#[test]
fn exp003_uniform_distribution() {
    let u = UniformDist::new(2.0, 5.0, QuantityUnit::new(UnitKind::Second)).unwrap();
    let d = DistributionSpec::Uniform(u.clone());
    // Analytical: mean=3.5, var=0.75
    assert!((u.mean() - 3.5).abs() < 1e-12);
    assert!((u.variance() - 0.75).abs() < 1e-12);
    assert!((u.pdf(3.0).unwrap() - 1.0 / 3.0).abs() < 1e-12);
    assert!((u.cdf(2.0).unwrap()).abs() < 1e-12);
    assert!((u.cdf(5.0).unwrap() - 1.0).abs() < 1e-12);
    assert!((u.cdf(3.5).unwrap() - 0.5).abs() < 1e-12);
    for p in [0.0, 0.1, 0.5, 0.9, 1.0] {
        let q = u.quantile(p).unwrap();
        let back = u.cdf(q).unwrap();
        assert!((back - p).abs() < CDF_ROUNDTRIP_TOL, "p={p} back={back}");
    }
    let mass = trapezoid_integrate_pdf(&d, 2.0, 5.0, 500).unwrap();
    assert!((mass - 1.0).abs() < 1e-3, "trap mass={mass}");
}

#[test]
fn exp004_triangular_distribution() {
    let t = TriangularDist::new(0.0, 1.0, 3.0, QuantityUnit::new(UnitKind::Second)).unwrap();
    // mean = (0+1+3)/3 = 4/3
    assert!((t.mean() - 4.0 / 3.0).abs() < 1e-12);
    let var_ref = (0.0 + 9.0 + 1.0 - 0.0 - 0.0 - 3.0) / 18.0; // (a²+b²+c²-ab-ac-bc)/18
    assert!((t.variance() - var_ref).abs() < 1e-12);
    assert!((t.cdf(0.0).unwrap()).abs() < 1e-12);
    assert!((t.cdf(3.0).unwrap() - 1.0).abs() < 1e-12);
    assert!((t.cdf(1.0).unwrap() - (1.0 - 0.0) / (3.0 - 0.0)).abs() < 1e-12); // (c-a)/(b-a)=1/3
    for p in [0.01, 0.25, 0.5, 0.75, 0.99] {
        let q = t.quantile(p).unwrap();
        let back = t.cdf(q).unwrap();
        assert!(
            (back - p).abs() < 1e-8,
            "tri roundtrip p={p} q={q} cdf={back}"
        );
    }
    // Boundary: mode at min
    let t2 = TriangularDist::new(0.0, 0.0, 2.0, QuantityUnit::new(UnitKind::Second)).unwrap();
    assert!(t2.pdf(0.0).unwrap().is_finite());
    assert!(TriangularDist::new(1.0, 0.0, 2.0, QuantityUnit::new(UnitKind::Second)).is_err());
}

#[test]
fn exp005_normal_distribution() {
    // Independent standard-normal references (widely published / high-precision tables).
    const REF_CDF_0: f64 = 0.5;
    const REF_CDF_1: f64 = 0.8413447460685429;
    const REF_CDF_M1: f64 = 0.1586552539314571;
    const REF_CDF_196: f64 = 0.9750021048517795;
    const REF_Q_05: f64 = 0.0;
    const REF_Q_0975: f64 = 1.959963984540054;
    const REF_PDF_0: f64 = 0.3989422804014327;

    let n = NormalDist::new(0.0, 1.0, QuantityUnit::dimensionless("z")).unwrap();
    let cdf0 = n.cdf(0.0).unwrap();
    let pdf0 = n.pdf(0.0).unwrap();
    let cdf1 = n.cdf(1.0).unwrap();
    let cdfm1 = n.cdf(-1.0).unwrap();
    let cdf196 = n.cdf(1.96).unwrap();
    let q05 = n.quantile(0.5).unwrap();
    let q0975 = n.quantile(0.975).unwrap();

    assert!(
        (cdf0 - REF_CDF_0).abs() <= NORMAL_CDF_ABS_TOL,
        "CDF(0) abs_err={}",
        (cdf0 - REF_CDF_0).abs()
    );
    assert!(
        (pdf0 - REF_PDF_0).abs() <= NORMAL_PDF_ABS_TOL,
        "PDF(0) abs_err={}",
        (pdf0 - REF_PDF_0).abs()
    );
    assert!(
        (cdf1 - REF_CDF_1).abs() <= NORMAL_CDF_ABS_TOL,
        "CDF(1) abs_err={} rel_err={}",
        (cdf1 - REF_CDF_1).abs(),
        ((cdf1 - REF_CDF_1) / REF_CDF_1).abs()
    );
    assert!(
        (cdfm1 - REF_CDF_M1).abs() <= NORMAL_CDF_ABS_TOL,
        "CDF(-1) abs_err={}",
        (cdfm1 - REF_CDF_M1).abs()
    );
    assert!(
        (cdf196 - REF_CDF_196).abs() <= 2e-15,
        "CDF(1.96) abs_err={}",
        (cdf196 - REF_CDF_196).abs()
    );
    assert!((q05 - REF_Q_05).abs() <= NORMAL_QUANTILE_ABS_TOL);
    assert!(
        (q0975 - REF_Q_0975).abs() <= NORMAL_QUANTILE_ABS_TOL,
        "Quantile(0.975) abs_err={}",
        (q0975 - REF_Q_0975).abs()
    );
    assert!((n.variance() - 1.0).abs() < 1e-15);

    // Symmetry: Φ(-z) = 1−Φ(z); pdf even
    assert!((cdfm1 - (1.0 - cdf1)).abs() <= NORMAL_CDF_ABS_TOL);
    assert!((n.pdf(1.0).unwrap() - n.pdf(-1.0).unwrap()).abs() <= NORMAL_PDF_ABS_TOL);

    // Monotonicity CDF / quantile; PDF nonnegative
    let xs = [-3.0, -1.0, 0.0, 1.0, 3.0];
    for w in xs.windows(2) {
        assert!(n.cdf(w[0]).unwrap() <= n.cdf(w[1]).unwrap());
    }
    let ps = [1e-6, 0.01, 0.1, 0.5, 0.9, 0.99, 1.0 - 1e-6];
    for w in ps.windows(2) {
        assert!(n.quantile(w[0]).unwrap() <= n.quantile(w[1]).unwrap());
    }
    for x in xs {
        assert!(n.pdf(x).unwrap() >= 0.0);
    }

    // CDF↔quantile round-trip (central + tails); report abs/rel via assert messages
    for p in [
        1e-8,
        1e-4,
        0.01,
        0.1,
        0.25,
        0.5,
        0.75,
        0.9,
        0.99,
        1.0 - 1e-4,
        1.0 - 1e-8,
    ] {
        let q = n.quantile(p).unwrap();
        let back = n.cdf(q).unwrap();
        let abs_err = (back - p).abs();
        let rel_err = if p > 0.0 { abs_err / p } else { abs_err };
        assert!(
            abs_err <= CDF_ROUNDTRIP_TOL,
            "roundtrip p={p} q={q} back={back} abs_err={abs_err} rel_err={rel_err}"
        );
    }

    // Non-unit mean/variance standardization
    let n2 = NormalDist::new(10.0, 2.0, QuantityUnit::new(UnitKind::Metre)).unwrap();
    assert!((n2.cdf(10.0).unwrap() - 0.5).abs() <= NORMAL_CDF_ABS_TOL);
    assert!((n2.cdf(12.0).unwrap() - REF_CDF_1).abs() <= NORMAL_CDF_ABS_TOL);
    assert!((n2.quantile(0.5).unwrap() - 10.0).abs() <= NORMAL_QUANTILE_ABS_TOL);

    // PDF integrates ≈ 1 over ±8σ
    let mass =
        trapezoid_integrate_pdf(&DistributionSpec::Normal(n.clone()), -8.0, 8.0, 8000).unwrap();
    assert!((mass - 1.0).abs() < 1e-4, "∫pdf mass={mass}");

    // Boundary API: p=0 and p=1 are infinite — rejected, not finite stand-ins
    assert!(n.quantile(0.0).is_err());
    assert!(n.quantile(1.0).is_err());
    assert!(n.quantile(-0.1).is_err());
    assert!(n.quantile(1.1).is_err());
    assert!(NormalDist::new(0.0, f64::INFINITY, QuantityUnit::dimensionless("z")).is_err());
    assert!(n.support_conflicts_physical_bounds(Some(0.0), None));

    // Sanity: free functions match
    assert!((standard_normal_cdf(1.0) - REF_CDF_1).abs() <= NORMAL_CDF_ABS_TOL);
    assert!((standard_normal_quantile(0.975) - REF_Q_0975).abs() <= NORMAL_QUANTILE_ABS_TOL);

    // Measured absolute errors (Directive 029 audit — printed under --nocapture).
    eprintln!(
        "m6b normal abs_err: CDF(0)={:.3e} CDF(1)={:.3e} CDF(-1)={:.3e} CDF(1.96)={:.3e} PDF(0)={:.3e} Q(0.5)={:.3e} Q(0.975)={:.3e}",
        (cdf0 - REF_CDF_0).abs(),
        (cdf1 - REF_CDF_1).abs(),
        (cdfm1 - REF_CDF_M1).abs(),
        (cdf196 - REF_CDF_196).abs(),
        (pdf0 - REF_PDF_0).abs(),
        (q05 - REF_Q_05).abs(),
        (q0975 - REF_Q_0975).abs()
    );
    let mut max_rt = 0.0_f64;
    for p in [
        1e-8,
        1e-4,
        0.01,
        0.1,
        0.25,
        0.5,
        0.75,
        0.9,
        0.99,
        1.0 - 1e-4,
        1.0 - 1e-8,
    ] {
        let back = n.cdf(n.quantile(p).unwrap()).unwrap();
        max_rt = max_rt.max((back - p).abs());
    }
    eprintln!("m6b normal max CDF∘quantile abs_err={max_rt:.3e}");
}

#[test]
fn exp006_discrete_alternatives() {
    let cat = case_syn_001_uncertainty().unwrap();
    let uw = &cat.models["UM-UNWEIGHTED-CAUSE"];
    match &uw.representation {
        UncertaintyRepresentation::UnweightedAlternatives { alternatives } => {
            assert_eq!(alternatives.labels.len(), 3);
        }
        _ => panic!("expected unweighted"),
    }
    let w = &cat.models["UM-WEIGHTED-MODE"];
    match &w.representation {
        UncertaintyRepresentation::WeightedAlternatives { distribution } => {
            let sum = match distribution {
                DistributionSpec::DiscreteWeighted(d) => {
                    d.outcomes.iter().map(|o| o.probability).sum::<f64>()
                }
                _ => panic!(),
            };
            assert!((sum - 1.0).abs() < PROB_TOL);
        }
        _ => panic!("expected weighted"),
    }
}

#[test]
fn exp007_distribution_validation() {
    assert!(UniformDist::new(1.0, 1.0, QuantityUnit::new(UnitKind::Second)).is_err());
    assert!(NormalDist::new(0.0, 0.0, QuantityUnit::new(UnitKind::Second)).is_err());
    assert!(NormalDist::new(f64::NAN, 1.0, QuantityUnit::new(UnitKind::Second)).is_err());
    assert!(DiscreteWeighted::from_probabilities(
        vec![DiscreteOutcome {
            label: "a".into(),
            value: Some(1.0),
            probability: 0.5,
        }],
        QuantityUnit::dimensionless("x"),
    )
    .is_err()); // sum ≠ 1
}

#[test]
fn exp008_units() {
    let c = QuantityUnit::new(UnitKind::CelsiusAbsolute);
    let k = QuantityUnit::new(UnitKind::Kelvin);
    let v = c.convert_value_to(0.0, &k).unwrap();
    assert!((v - 273.15).abs() < 1e-9);
    let back = k.convert_value_to(v, &c).unwrap();
    assert!(back.abs() < 1e-9);
    // Absolute ≠ difference
    assert!(c
        .require_compatible(&QuantityUnit::new(UnitKind::KelvinDifference))
        .is_err());
    // Temperature differences: °C_diff ↔ K_diff identity (same scale)
    let kd = QuantityUnit::new(UnitKind::KelvinDifference);
    let cd = QuantityUnit::new(UnitKind::CelsiusDifference);
    assert!(kd.require_compatible(&cd).is_ok());
    assert!((kd.convert_value_to(5.0, &cd).unwrap() - 5.0).abs() < 1e-15);

    let iv = BoundedInterval::closed(-20.0, -10.0, c).unwrap();
    let ik = iv.convert_units(&k).unwrap();
    assert!((ik.lower - 253.15).abs() < 1e-6);
    assert!((ik.upper - 263.15).abs() < 1e-6);

    // Voltage is electric potential — never dimensionless
    let volt = QuantityUnit::new(UnitKind::Volt);
    assert_eq!(
        volt.dimension(),
        nullwake_sim::uncertainty::quantity::Dimension::ElectricPotential
    );
    assert!(volt
        .require_compatible(&QuantityUnit::dimensionless("V"))
        .is_err());
    let cat = case_syn_001_uncertainty().unwrap();
    assert_eq!(cat.models["UM-E-INSTRUMENT-V"].units.kind, UnitKind::Volt);

    // Variance / density / std-dev / probability semantics
    let metres = QuantityUnit::new(UnitKind::Metre);
    let var_u = metres.variance_unit().unwrap();
    assert_eq!(var_u.scale_power, 2);
    assert!(metres.require_compatible(&var_u).is_err());
    let dens = metres.density_unit().unwrap();
    assert_eq!(dens.scale_power, -1);
    assert_eq!(metres.std_dev_unit().scale_power, 0);
    let prob = QuantityUnit::probability();
    assert_eq!(
        prob.dimension(),
        nullwake_sim::uncertainty::quantity::Dimension::Dimensionless
    );
    assert!(prob.variance_unit().is_err());
}

#[test]
fn exp009_epistemic_versus_aleatory() {
    let cat = case_syn_001_uncertainty().unwrap();
    assert_eq!(
        cat.models["UM-A-UNKNOWN-FAIL-TIME"].uncertainty_kind,
        UncertaintyKind::Epistemic
    );
    assert!(matches!(
        cat.models["UM-A-UNKNOWN-FAIL-TIME"].representation,
        UncertaintyRepresentation::Unknown { .. }
    ));
    assert_eq!(
        cat.models["UM-E-INSTRUMENT-V"].uncertainty_kind,
        UncertaintyKind::Aleatory
    );
    // Classification did not invent a distribution for Unknown
}

#[test]
fn exp010_provenance_dependencies() {
    let cat = case_syn_001_uncertainty().unwrap();
    let d = &cat.dependencies["DEP-F-SHARED-CAL"];
    assert_eq!(d.kind, DependencyKind::ProvenanceDependency);
    assert!(matches!(
        d.statistical,
        Some(StatisticalRelation::UnknownDependence)
    ));
    // Invented correlation on provenance dep rejected
    let bad = DependencyDeclaration {
        schema_version: DEPENDENCY_SCHEMA_VERSION.into(),
        dependency_id: "bad".into(),
        quantity_a: "a".into(),
        quantity_b: "b".into(),
        kind: DependencyKind::ProvenanceDependency,
        statistical: Some(StatisticalRelation::CorrelationCoefficient {
            rho: 0.9,
            interpretation_assumptions: "joint_normal".into(),
        }),
        shared_evidence_refs: vec!["x".into()],
        notes: None,
        digest: None,
    };
    assert!(bad.validate().is_err());
}

#[test]
fn exp011_statistical_independence() {
    let cat = case_syn_001_uncertainty().unwrap();
    let indep = &cat.dependencies["DEP-INDEP-DEMO"];
    assert!(matches!(
        indep.statistical,
        Some(StatisticalRelation::ExplicitIndependence)
    ));
    let unk = &cat.dependencies["DEP-H-DURATION-UNKNOWN"];
    assert_eq!(unk.kind, DependencyKind::UnknownDependency);
    assert!(!matches!(
        unk.statistical,
        Some(StatisticalRelation::ExplicitIndependence)
    ));
}

#[test]
fn exp012_deterministic_relationships() {
    let mut models = BTreeMap::new();
    let base = UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "m1".into(),
        quantity_id: "x".into(),
        uncertainty_kind: UncertaintyKind::Epistemic,
        representation: UncertaintyRepresentation::BoundedInterval {
            interval: BoundedInterval::closed(1.0, 3.0, QuantityUnit::new(UnitKind::Metre))
                .unwrap(),
        },
        units: QuantityUnit::new(UnitKind::Metre),
        assumption_justification: None,
        evidence_refs: vec![],
        originator: None,
        hypothetical: true,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    }
    .with_digest()
    .unwrap();
    models.insert(base.model_id.clone(), base);
    let req = DerivedQuantityRequest::Affine(AffineTransform {
        schema_version: TRANSFORM_SCHEMA_VERSION.into(),
        a: 2.0,
        b: 1.0,
        input_quantity: "x".into(),
        output_quantity: "y".into(),
        output_units: QuantityUnit::new(UnitKind::Metre),
        notes: None,
    });
    match derive_from_models(&req, &models, &[]).unwrap() {
        TransformResult::Interval(i) => {
            assert!((i.lower - 3.0).abs() < 1e-12);
            assert!((i.upper - 7.0).abs() < 1e-12);
        }
        other => panic!("expected interval {other:?}"),
    }
}

#[test]
fn exp013_correlation_constraints() {
    assert!(validate_correlation_matrix(&[vec![1.0, 0.5], vec![0.5, 1.0]], 1e-9).is_ok());
    assert!(validate_correlation_matrix(&[vec![1.0, 2.0], vec![2.0, 1.0]], 1e-9).is_err());
    assert!(validate_correlation_matrix(&[vec![1.0, 0.5], vec![0.4, 1.0]], 1e-9).is_err());
    // PSD fail
    assert!(validate_correlation_matrix(&[vec![1.0, 0.99], vec![0.99, 0.5]], 1e-9).is_err());
}

#[test]
fn exp014_physical_constraints() {
    let cat = case_syn_001_uncertainty().unwrap();
    let c = &cat.constraints["CON-G-MASS-POSITIVE"];
    let m = &cat.models["UM-G-MASS-NORMAL"];
    let ev = c.evaluate_model(m);
    assert!(
        matches!(ev, ConstraintEval::DistributionSupportConflict { .. }),
        "{ev:?}"
    );
    let mut assign = BTreeMap::new();
    assign.insert("equipment_mass".into(), -1.0);
    assert_eq!(c.evaluate_assignment(&assign), ConstraintEval::Violated);
    assign.insert("equipment_mass".into(), 2.0);
    assert_eq!(c.evaluate_assignment(&assign), ConstraintEval::Satisfied);
}

#[test]
fn exp015_derived_variable_uncertainty() {
    let r = variance_of_sum(1.0, 1.0, None);
    assert!(matches!(
        r,
        TransformResult::InsufficientDependencyInformation { .. }
    ));
    let dep = DependencyDeclaration {
        schema_version: DEPENDENCY_SCHEMA_VERSION.into(),
        dependency_id: "d".into(),
        quantity_a: "a".into(),
        quantity_b: "b".into(),
        kind: DependencyKind::StatisticalDependency,
        statistical: Some(StatisticalRelation::ExplicitIndependence),
        shared_evidence_refs: vec![],
        notes: None,
        digest: None,
    };
    let r2 = variance_of_sum(1.0, 1.0, Some(&dep));
    match r2 {
        TransformResult::Unsupported { reason } => {
            assert!(reason.contains("2"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn exp016_model_alternatives() {
    let cat = case_syn_001_uncertainty().unwrap();
    assert!(cat.models.contains_key("UM-C-UNIFORM-TIMING"));
    assert!(cat.models.contains_key("UM-D-TRIANGULAR-TIMING"));
    assert_ne!(
        cat.models["UM-C-UNIFORM-TIMING"].digest,
        cat.models["UM-D-TRIANGULAR-TIMING"].digest
    );
    match &cat.models["UM-ALT-TIMING-SET"].representation {
        UncertaintyRepresentation::ModelAlternatives { alternatives } => {
            assert_eq!(alternatives.len(), 2);
        }
        _ => panic!(),
    }
}

#[test]
fn exp017_revision_preservation() {
    let cat = case_syn_001_uncertainty().unwrap();
    let orig = &cat.models["UM-C-UNIFORM-TIMING"];
    let rev = &cat.models["UM-C-UNIFORM-TIMING-R1"];
    assert_eq!(rev.revises.as_deref(), Some("UM-C-UNIFORM-TIMING"));
    assert!(cat.models.contains_key("UM-C-UNIFORM-TIMING"));
    assert_ne!(orig.digest, rev.digest);
}

#[test]
fn exp018_canonical_determinism() {
    let a = case_syn_001_uncertainty().unwrap();
    let b = case_syn_001_uncertainty().unwrap();
    assert_eq!(a.compute_digest().unwrap(), b.compute_digest().unwrap());
    assert_eq!(UNC_CATALOG_SCHEMA_VERSION, "1.0.0");
}

#[test]
fn exp019_evidence_isolation() {
    let before = case_syn_001().unwrap();
    let dig = before.compute_digest().unwrap();
    let _unc = case_syn_001_uncertainty().unwrap();
    let after = case_syn_001().unwrap();
    assert_eq!(after.compute_digest().unwrap(), dig);
    assert_eq!(before.evidence.len(), after.evidence.len());
}

#[test]
fn exp020_physics_isolation() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../configs/examples/m5e_exp001_integrated_baseline.toml");
    let cfg = ExperimentConfig::load_toml(&root).unwrap();
    let before = SimulationEngine::run(&cfg).unwrap();
    let _ = case_syn_001_uncertainty().unwrap();
    let after = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(after.final_state_hash, before.final_state_hash);
}

#[test]
fn exp021_integrity_and_tampering() {
    let cat = case_syn_001_uncertainty().unwrap();
    let trusted = UncertaintyCatalogManifest::from_catalog(&cat).unwrap();
    cat.verify_manifest(&trusted).unwrap();
    assert!(trusted.trust_root.is_none());
    assert!(trusted
        .integrity_note
        .contains("do not establish authenticity"));

    let mut t = cat.clone();
    match &mut t
        .models
        .get_mut("UM-C-UNIFORM-TIMING")
        .unwrap()
        .representation
    {
        UncertaintyRepresentation::ProbabilityDistribution { distribution } => {
            *distribution = DistributionSpec::Uniform(
                UniformDist::new(0.0, 1.0, QuantityUnit::new(UnitKind::Second)).unwrap(),
            );
        }
        _ => panic!(),
    }
    t.models.get_mut("UM-C-UNIFORM-TIMING").unwrap().digest = None;
    t.catalog_digest = None;
    assert!(t.verify_manifest(&trusted).is_err());

    let mut t = cat.clone();
    t.dependencies
        .get_mut("DEP-F-SHARED-CAL")
        .unwrap()
        .shared_evidence_refs
        .push("TAMPER".into());
    t.dependencies.get_mut("DEP-F-SHARED-CAL").unwrap().digest = None;
    t.catalog_digest = None;
    assert!(t.verify_manifest(&trusted).is_err());

    let mut t = cat.clone();
    t.constraints.get_mut("CON-G-MASS-POSITIVE").unwrap().notes = Some("tampered".into());
    t.constraints.get_mut("CON-G-MASS-POSITIVE").unwrap().digest = None;
    t.catalog_digest = None;
    assert!(t.verify_manifest(&trusted).is_err());
}

#[test]
fn exp022_complete_synthetic_uncertainty_report() {
    let cat = case_syn_001_uncertainty().unwrap();
    let report = cat.report().unwrap();
    assert!(report.contains("CASE-SYN-001-U"));
    assert!(report.contains("UM-A-UNKNOWN-FAIL-TIME"));
    assert!(report.contains("do not establish authenticity") || report.contains("Integrity"));
    let dig = cat.compute_digest().unwrap();
    assert_eq!(
        dig,
        case_syn_001_uncertainty()
            .unwrap()
            .compute_digest()
            .unwrap()
    );
    eprintln!("CASE-SYN-001-U catalog_digest={dig}");
}

#[test]
fn bench_uncertainty_scaling() {
    let scales = [10usize, 100, 1000];
    let mut rows = Vec::new();
    for n in scales {
        let mut cat = UncertaintyCatalog::new(format!("bench-{n}"));
        for i in 0..n {
            let lo = i as f64;
            let hi = lo + 1.0;
            cat.insert_model(
                UncertaintyModel {
                    schema_version: MODEL_SCHEMA_VERSION.into(),
                    model_id: format!("M{i:05}"),
                    quantity_id: format!("Q{i:05}"),
                    uncertainty_kind: UncertaintyKind::Epistemic,
                    representation: UncertaintyRepresentation::ProbabilityDistribution {
                        distribution: DistributionSpec::Uniform(
                            UniformDist::new(lo, hi, QuantityUnit::new(UnitKind::Second)).unwrap(),
                        ),
                    },
                    units: QuantityUnit::new(UnitKind::Second),
                    assumption_justification: Some("bench".into()),
                    evidence_refs: vec![],
                    originator: None,
                    hypothetical: true,
                    revises: None,
                    revision_reason: None,
                    revision_id: None,
                    digest: None,
                }
                .with_digest()
                .unwrap(),
            )
            .unwrap();
        }
        let t0 = Instant::now();
        let _ = cat.validate().unwrap();
        let validate_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = Instant::now();
        let dig = cat.compute_digest().unwrap();
        let digest_ms = t1.elapsed().as_secs_f64() * 1000.0;
        let t2 = Instant::now();
        for m in cat.models.values() {
            if let UncertaintyRepresentation::ProbabilityDistribution { distribution } =
                &m.representation
            {
                let _ = distribution.cdf(0.5);
                let _ = distribution.quantile(0.5);
            }
        }
        let eval_ms = t2.elapsed().as_secs_f64() * 1000.0;
        rows.push((n, validate_ms, digest_ms, eval_ms, dig));
    }
    eprintln!("m6b bench: {rows:?}");
    assert!(rows[0].1 < 5_000.0);
}
