//! Synthetic M6C fixtures: uncertainty models + reviewed bindings for two-agent expedition.

use crate::config::ExperimentConfig;
use crate::error::Result;
use crate::uncertainty::catalog::UncertaintyCatalog;
use crate::uncertainty::classification::UncertaintyKind;
use crate::uncertainty::constraint::{
    AdmissibilityConstraint, ConstraintKind, CONSTRAINT_SCHEMA_VERSION,
};
use crate::uncertainty::dependency::{
    DependencyDeclaration, DependencyKind, StatisticalRelation, DEPENDENCY_SCHEMA_VERSION,
};
use crate::uncertainty::distribution::{
    DiscreteOutcome, DiscreteWeighted, DistributionSpec, NormalDist, TriangularDist, UniformDist,
};
use crate::uncertainty::interval::BoundedInterval;
use crate::uncertainty::model::{
    UncertaintyModel, UncertaintyRepresentation, MODEL_SCHEMA_VERSION,
};
use crate::uncertainty::quantity::{QuantityUnit, UnitKind};

use super::parameter_binding::{
    BindingReviewStatus, BindingTransformation, ParameterBinding, ParameterBindingGroup,
    ParameterTargetId, ReviewedBindingRegistry, BINDING_SCHEMA_VERSION,
};

pub fn m6c_base_config() -> Result<ExperimentConfig> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../configs/examples/m4d_factor_b.toml");
    ExperimentConfig::load_toml(&path)
}

pub fn case_syn_001_ensemble_uncertainty() -> Result<UncertaintyCatalog> {
    let mut cat = UncertaintyCatalog::new("CASE-SYN-001-E");
    cat.title = Some("M6C synthetic ensemble uncertainty companion".into());
    cat.evidence_catalog_ref = Some("CASE-SYN-001".into());

    cat.insert_model(
        UncertaintyModel {
            schema_version: MODEL_SCHEMA_VERSION.into(),
            model_id: "UM-SPEED-BOUNDED".into(),
            quantity_id: "agent_a_walk_speed".into(),
            uncertainty_kind: UncertaintyKind::Epistemic,
            representation: UncertaintyRepresentation::BoundedInterval {
                interval: BoundedInterval::closed(
                    0.8,
                    1.2,
                    QuantityUnit::new(UnitKind::MetrePerSecond),
                )?,
            },
            units: QuantityUnit::new(UnitKind::MetrePerSecond),
            assumption_justification: None,
            evidence_refs: vec![],
            originator: None,
            hypothetical: true,
            revises: None,
            revision_reason: None,
            revision_id: None,
            digest: None,
        }
        .with_digest()?,
    )?;

    cat.insert_model(
        UncertaintyModel {
            schema_version: MODEL_SCHEMA_VERSION.into(),
            model_id: "UM-SPEED-UNIFORM".into(),
            quantity_id: "agent_a_walk_speed".into(),
            uncertainty_kind: UncertaintyKind::Aleatory,
            representation: UncertaintyRepresentation::ProbabilityDistribution {
                distribution: DistributionSpec::Uniform(UniformDist::new(
                    0.8,
                    1.2,
                    QuantityUnit::new(UnitKind::MetrePerSecond),
                )?),
            },
            units: QuantityUnit::new(UnitKind::MetrePerSecond),
            assumption_justification: Some(
                "Synthetic uniform on [0.8,1.2] m/s for probability-weighted demos only".into(),
            ),
            evidence_refs: vec![],
            originator: None,
            hypothetical: true,
            revises: None,
            revision_reason: None,
            revision_id: None,
            digest: None,
        }
        .with_digest()?,
    )?;

    cat.insert_model(
        UncertaintyModel {
            schema_version: MODEL_SCHEMA_VERSION.into(),
            model_id: "UM-SPEED-TRIANGULAR".into(),
            quantity_id: "agent_a_walk_speed".into(),
            uncertainty_kind: UncertaintyKind::Aleatory,
            representation: UncertaintyRepresentation::ProbabilityDistribution {
                distribution: DistributionSpec::Triangular(TriangularDist::new(
                    0.8,
                    1.0,
                    1.2,
                    QuantityUnit::new(UnitKind::MetrePerSecond),
                )?),
            },
            units: QuantityUnit::new(UnitKind::MetrePerSecond),
            assumption_justification: Some("Synthetic triangular speed model".into()),
            evidence_refs: vec![],
            originator: None,
            hypothetical: true,
            revises: None,
            revision_reason: None,
            revision_id: None,
            digest: None,
        }
        .with_digest()?,
    )?;

    cat.insert_model(
        UncertaintyModel {
            schema_version: MODEL_SCHEMA_VERSION.into(),
            model_id: "UM-CACHE-X-BOUNDED".into(),
            quantity_id: "cache_x".into(),
            uncertainty_kind: UncertaintyKind::Epistemic,
            representation: UncertaintyRepresentation::BoundedInterval {
                interval: BoundedInterval::closed(55.0, 65.0, QuantityUnit::new(UnitKind::Metre))?,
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
        .with_digest()?,
    )?;

    cat.insert_model(
        UncertaintyModel {
            schema_version: MODEL_SCHEMA_VERSION.into(),
            model_id: "UM-CACHE-Y-BOUNDED".into(),
            quantity_id: "cache_y".into(),
            uncertainty_kind: UncertaintyKind::Epistemic,
            representation: UncertaintyRepresentation::BoundedInterval {
                interval: BoundedInterval::closed(15.0, 25.0, QuantityUnit::new(UnitKind::Metre))?,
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
        .with_digest()?,
    )?;

    cat.insert_model(
        UncertaintyModel {
            schema_version: MODEL_SCHEMA_VERSION.into(),
            model_id: "UM-SUPPLY-DISCRETE".into(),
            quantity_id: "cache_initial_quantity".into(),
            uncertainty_kind: UncertaintyKind::Epistemic,
            representation: UncertaintyRepresentation::WeightedAlternatives {
                distribution: DistributionSpec::DiscreteWeighted(
                    DiscreteWeighted::from_probabilities(
                        vec![
                            DiscreteOutcome {
                                label: "one".into(),
                                value: Some(1.0),
                                probability: 0.6,
                            },
                            DiscreteOutcome {
                                label: "two".into(),
                                value: Some(2.0),
                                probability: 0.4,
                            },
                        ],
                        QuantityUnit::dimensionless("ration_count"),
                    )?,
                ),
            },
            units: QuantityUnit::dimensionless("ration_count"),
            assumption_justification: Some(
                "Synthetic discrete supply alternatives with explicit weights".into(),
            ),
            evidence_refs: vec![],
            originator: None,
            hypothetical: true,
            revises: None,
            revision_reason: None,
            revision_id: None,
            digest: None,
        }
        .with_digest()?,
    )?;

    cat.insert_model(
        UncertaintyModel {
            schema_version: MODEL_SCHEMA_VERSION.into(),
            model_id: "UM-SPEED-NORMAL-UNCONSTRAINED".into(),
            quantity_id: "agent_a_walk_speed".into(),
            uncertainty_kind: UncertaintyKind::Aleatory,
            representation: UncertaintyRepresentation::ProbabilityDistribution {
                distribution: DistributionSpec::Normal(NormalDist::new(
                    1.0,
                    0.05,
                    QuantityUnit::new(UnitKind::MetrePerSecond),
                )?),
            },
            units: QuantityUnit::new(UnitKind::MetrePerSecond),
            assumption_justification: Some(
                "Normal speed with small σ so practically positive; still unbounded support".into(),
            ),
            evidence_refs: vec![],
            originator: None,
            hypothetical: true,
            revises: None,
            revision_reason: None,
            revision_id: None,
            digest: None,
        }
        .with_digest()?,
    )?;

    cat.insert_model(
        UncertaintyModel {
            schema_version: MODEL_SCHEMA_VERSION.into(),
            model_id: "UM-SPEED-NORMAL-BAD".into(),
            quantity_id: "agent_a_walk_speed".into(),
            uncertainty_kind: UncertaintyKind::Aleatory,
            representation: UncertaintyRepresentation::ProbabilityDistribution {
                distribution: DistributionSpec::Normal(NormalDist::new(
                    0.0,
                    1.0,
                    QuantityUnit::new(UnitKind::MetrePerSecond),
                )?),
            },
            units: QuantityUnit::new(UnitKind::MetrePerSecond),
            assumption_justification: Some(
                "Intentionally conflicts with positive-speed constraint".into(),
            ),
            evidence_refs: vec![],
            originator: None,
            hypothetical: true,
            revises: None,
            revision_reason: None,
            revision_id: None,
            digest: None,
        }
        .with_digest()?,
    )?;

    cat.insert_model(
        UncertaintyModel {
            schema_version: MODEL_SCHEMA_VERSION.into(),
            model_id: "UM-SPEED-UNKNOWN".into(),
            quantity_id: "agent_a_walk_speed".into(),
            uncertainty_kind: UncertaintyKind::Epistemic,
            representation: UncertaintyRepresentation::Unknown {
                reason: "no justified speed range for this synthetic probe".into(),
                classification_note: None,
            },
            units: QuantityUnit::new(UnitKind::MetrePerSecond),
            assumption_justification: None,
            evidence_refs: vec![],
            originator: None,
            hypothetical: true,
            revises: None,
            revision_reason: None,
            revision_id: None,
            digest: None,
        }
        .with_digest()?,
    )?;

    // Independent quantities for joint sampling demos
    cat.insert_dependency(DependencyDeclaration {
        schema_version: DEPENDENCY_SCHEMA_VERSION.into(),
        dependency_id: "DEP-SPEED-SUPPLY-INDEP".into(),
        quantity_a: "agent_a_walk_speed".into(),
        quantity_b: "cache_initial_quantity".into(),
        kind: DependencyKind::StatisticalDependency,
        statistical: Some(StatisticalRelation::ExplicitIndependence),
        shared_evidence_refs: vec![],
        notes: Some("Synthetic independence for Mode D demos".into()),
        digest: None,
    })?;

    cat.insert_dependency(DependencyDeclaration {
        schema_version: DEPENDENCY_SCHEMA_VERSION.into(),
        dependency_id: "DEP-CACHE-XY-UNKNOWN".into(),
        quantity_a: "cache_x".into(),
        quantity_b: "cache_y".into(),
        kind: DependencyKind::UnknownDependency,
        statistical: Some(StatisticalRelation::UnknownDependence),
        shared_evidence_refs: vec![],
        notes: Some("Unknown spatial dependence — refuse joint probability sampling".into()),
        digest: None,
    })?;

    cat.insert_constraint(
        AdmissibilityConstraint {
            schema_version: CONSTRAINT_SCHEMA_VERSION.into(),
            constraint_id: "CON-SPEED-POSITIVE".into(),
            definition: ConstraintKind::Positive {
                quantity_id: "agent_a_walk_speed".into(),
            },
            notes: Some("Movement speed must be positive".into()),
            digest: None,
        }
        .with_digest()?,
    )?;

    Ok(cat)
}

fn reviewed() -> BindingReviewStatus {
    BindingReviewStatus::Reviewed {
        reviewer_identity: None,
        review_time_unix: None,
        trust_limitation:
            "No authentication trust root for review claims; digest establishes integrity only."
                .into(),
    }
}

pub fn case_syn_001_ensemble_bindings(unc: &UncertaintyCatalog) -> Result<ReviewedBindingRegistry> {
    let mut reg = ReviewedBindingRegistry::new();

    let speed_dig = unc.models["UM-SPEED-BOUNDED"].digest.clone().unwrap();
    let speed_u_dig = unc.models["UM-SPEED-UNIFORM"].digest.clone().unwrap();
    let speed_t_dig = unc.models["UM-SPEED-TRIANGULAR"].digest.clone().unwrap();
    let speed_n_dig = unc.models["UM-SPEED-NORMAL-UNCONSTRAINED"]
        .digest
        .clone()
        .unwrap();
    let speed_bad = unc.models["UM-SPEED-NORMAL-BAD"].digest.clone().unwrap();
    let cx = unc.models["UM-CACHE-X-BOUNDED"].digest.clone().unwrap();
    let cy = unc.models["UM-CACHE-Y-BOUNDED"].digest.clone().unwrap();
    let supply = unc.models["UM-SUPPLY-DISCRETE"].digest.clone().unwrap();
    let unk = unc.models["UM-SPEED-UNKNOWN"].digest.clone().unwrap();

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-SPEED-BOUNDED".into(),
        uncertainty_model_id: "UM-SPEED-BOUNDED".into(),
        uncertainty_model_digest: speed_dig,
        target_id: ParameterTargetId::AgentWalkSpeed,
        resource_id: None,
        agent_id: Some("agent-a".into()),
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Map bounded speed interval to agent-a walk_speed for sweeps".into(),
        review: reviewed(),
        constraint_refs: vec!["CON-SPEED-POSITIVE".into()],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-SPEED-UNIFORM".into(),
        uncertainty_model_id: "UM-SPEED-UNIFORM".into(),
        uncertainty_model_digest: speed_u_dig,
        target_id: ParameterTargetId::AgentWalkSpeed,
        resource_id: None,
        agent_id: Some("agent-a".into()),
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Approved uniform speed sampling for Mode D".into(),
        review: reviewed(),
        constraint_refs: vec!["CON-SPEED-POSITIVE".into()],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-SPEED-TRI".into(),
        uncertainty_model_id: "UM-SPEED-TRIANGULAR".into(),
        uncertainty_model_digest: speed_t_dig,
        target_id: ParameterTargetId::AgentWalkSpeed,
        resource_id: None,
        agent_id: Some("agent-a".into()),
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Approved triangular speed sampling".into(),
        review: reviewed(),
        constraint_refs: vec!["CON-SPEED-POSITIVE".into()],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-SPEED-NORMAL".into(),
        uncertainty_model_id: "UM-SPEED-NORMAL-UNCONSTRAINED".into(),
        uncertainty_model_digest: speed_n_dig,
        target_id: ParameterTargetId::AgentWalkSpeed,
        resource_id: None,
        agent_id: Some("agent-a".into()),
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Small-σ normal; practically positive".into(),
        review: reviewed(),
        constraint_refs: vec![],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-SPEED-NORMAL-BAD".into(),
        uncertainty_model_id: "UM-SPEED-NORMAL-BAD".into(),
        uncertainty_model_digest: speed_bad,
        target_id: ParameterTargetId::AgentWalkSpeed,
        resource_id: None,
        agent_id: Some("agent-a".into()),
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Intentional support conflict probe".into(),
        review: reviewed(),
        constraint_refs: vec!["CON-SPEED-POSITIVE".into()],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-SPEED-UNREVIEWED".into(),
        uncertainty_model_id: "UM-SPEED-BOUNDED".into(),
        uncertainty_model_digest: unc.models["UM-SPEED-BOUNDED"].digest.clone().unwrap(),
        target_id: ParameterTargetId::AgentWalkSpeed,
        resource_id: None,
        agent_id: Some("agent-a".into()),
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Exists but not reviewed".into(),
        review: BindingReviewStatus::Unreviewed,
        constraint_refs: vec![],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-SPEED-UNKNOWN".into(),
        uncertainty_model_id: "UM-SPEED-UNKNOWN".into(),
        uncertainty_model_digest: unk,
        target_id: ParameterTargetId::AgentWalkSpeed,
        resource_id: None,
        agent_id: Some("agent-a".into()),
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Probe: unknown must not fabricate assignments".into(),
        review: reviewed(),
        constraint_refs: vec![],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-CACHE-X".into(),
        uncertainty_model_id: "UM-CACHE-X-BOUNDED".into(),
        uncertainty_model_digest: cx,
        target_id: ParameterTargetId::ResourceCacheX,
        resource_id: Some("cache-1".into()),
        agent_id: None,
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Cache x within domain".into(),
        review: reviewed(),
        constraint_refs: vec![],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-CACHE-Y".into(),
        uncertainty_model_id: "UM-CACHE-Y-BOUNDED".into(),
        uncertainty_model_digest: cy,
        target_id: ParameterTargetId::ResourceCacheY,
        resource_id: Some("cache-1".into()),
        agent_id: None,
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Cache y within domain".into(),
        review: reviewed(),
        constraint_refs: vec![],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-KNOWN-X".into(),
        uncertainty_model_id: "UM-CACHE-X-BOUNDED".into(),
        uncertainty_model_digest: unc.models["UM-CACHE-X-BOUNDED"].digest.clone().unwrap(),
        target_id: ParameterTargetId::AgentKnownCacheX,
        resource_id: None,
        agent_id: Some("agent-a".into()),
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Atomic with cache x — agent-a knowledge only".into(),
        review: reviewed(),
        constraint_refs: vec![],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-KNOWN-Y".into(),
        uncertainty_model_id: "UM-CACHE-Y-BOUNDED".into(),
        uncertainty_model_digest: unc.models["UM-CACHE-Y-BOUNDED"].digest.clone().unwrap(),
        target_id: ParameterTargetId::AgentKnownCacheY,
        resource_id: None,
        agent_id: Some("agent-a".into()),
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Atomic with cache y — agent-a knowledge only".into(),
        review: reviewed(),
        constraint_refs: vec![],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-SUPPLY".into(),
        uncertainty_model_id: "UM-SUPPLY-DISCRETE".into(),
        uncertainty_model_digest: supply,
        target_id: ParameterTargetId::ResourceInitialQuantity,
        resource_id: Some("cache-1".into()),
        agent_id: None,
        transformation: BindingTransformation::Identity,
        evidence_refs: vec![],
        justification: "Discrete supply alternatives".into(),
        review: reviewed(),
        constraint_refs: vec![],
        digest: None,
    })?;

    reg.insert_binding(ParameterBinding {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        binding_id: "BIND-SPEED-AFFINE".into(),
        uncertainty_model_id: "UM-SPEED-BOUNDED".into(),
        uncertainty_model_digest: unc.models["UM-SPEED-BOUNDED"].digest.clone().unwrap(),
        target_id: ParameterTargetId::AgentWalkSpeed,
        resource_id: None,
        agent_id: Some("agent-b".into()),
        transformation: BindingTransformation::Affine { a: 1.0, b: 0.0 },
        evidence_refs: vec![],
        justification: "Affine identity to agent-b for stream-independence demos".into(),
        review: reviewed(),
        constraint_refs: vec!["CON-SPEED-POSITIVE".into()],
        digest: None,
    })?;

    reg.insert_group(ParameterBindingGroup {
        schema_version: BINDING_SCHEMA_VERSION.into(),
        group_id: "GROUP-CACHE-ATOM".into(),
        member_binding_ids: vec![
            "BIND-CACHE-X".into(),
            "BIND-CACHE-Y".into(),
            "BIND-KNOWN-X".into(),
            "BIND-KNOWN-Y".into(),
        ],
        justification: "Cache move + agent-a knowledge; agent-b must not receive coords".into(),
        digest: None,
    })?;

    Ok(reg)
}
