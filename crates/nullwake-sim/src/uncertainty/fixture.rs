//! CASE-SYN-001-U: Uncertainty companion to the fictional research-station case.
//! Does not modify M6A evidence content.

use crate::error::Result;

use super::catalog::UncertaintyCatalog;
use super::classification::UncertaintyKind;
use super::constraint::{AdmissibilityConstraint, ConstraintKind, CONSTRAINT_SCHEMA_VERSION};
use super::dependency::{
    DependencyDeclaration, DependencyKind, StatisticalRelation, DEPENDENCY_SCHEMA_VERSION,
};
use super::distribution::{
    DiscreteOutcome, DiscreteWeighted, DistributionSpec, NormalDist, TriangularDist, UniformDist,
};
use super::interval::BoundedInterval;
use super::model::{
    DiscreteAlternativeSet, ModelAlternative, UncertaintyModel, UncertaintyRepresentation,
    MODEL_SCHEMA_VERSION,
};
use super::quantity::{QuantityUnit, UnitKind};

pub fn case_syn_001_uncertainty() -> Result<UncertaintyCatalog> {
    let mut cat = UncertaintyCatalog::new("CASE-SYN-001-U");
    cat.title = Some("Remote Research Station — uncertainty models (synthetic)".into());
    cat.evidence_catalog_ref = Some("CASE-SYN-001".into());

    // Model A: Unknown failure time
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-A-UNKNOWN-FAIL-TIME".into(),
        quantity_id: "failure_time".into(),
        uncertainty_kind: UncertaintyKind::Epistemic,
        representation: UncertaintyRepresentation::Unknown {
            reason: "Available record does not justify a numerical interval for failure time"
                .into(),
            classification_note: Some(
                "Epistemic unknown — does not imply uniform or any distribution".into(),
            ),
        },
        units: QuantityUnit::new(UnitKind::Second),
        assumption_justification: None,
        evidence_refs: vec!["EV-GAP-INSP".into()],
        originator: Some("analyst-synth".into()),
        hypothetical: false,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    // Model B: Bounded failure window (interval only)
    let window = BoundedInterval::closed(
        4_078_620_000.0,
        4_078_640_000.0,
        QuantityUnit::new(UnitKind::Second),
    )?;
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-B-BOUNDED-WINDOW".into(),
        quantity_id: "failure_window".into(),
        uncertainty_kind: UncertaintyKind::Epistemic,
        representation: UncertaintyRepresentation::BoundedInterval {
            interval: window.clone(),
        },
        units: QuantityUnit::new(UnitKind::Second),
        assumption_justification: Some(
            "Interval from derived calc evidence; no probability model selected".into(),
        ),
        evidence_refs: vec!["EV-CALC-01".into(), "CL-FAIL-WINDOW".into()],
        originator: Some("analyst-synth".into()),
        hypothetical: false,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    // Model C: Hypothetical uniform timing
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-C-UNIFORM-TIMING".into(),
        quantity_id: "failure_window".into(),
        uncertainty_kind: UncertaintyKind::Epistemic,
        representation: UncertaintyRepresentation::ProbabilityDistribution {
            distribution: DistributionSpec::Uniform(UniformDist::new(
                4_078_620_000.0,
                4_078_640_000.0,
                QuantityUnit::new(UnitKind::Second),
            )?),
        },
        units: QuantityUnit::new(UnitKind::Second),
        assumption_justification: Some(
            "Researcher explicitly assumes uniform probability within the supported interval \
             — this is a modeling decision, not implied by the interval alone"
                .into(),
        ),
        evidence_refs: vec!["EV-CALC-01".into()],
        originator: Some("researcher-A-synth".into()),
        hypothetical: true,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    // Model D: Triangular timing alternative
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-D-TRIANGULAR-TIMING".into(),
        quantity_id: "failure_window".into(),
        uncertainty_kind: UncertaintyKind::Epistemic,
        representation: UncertaintyRepresentation::ProbabilityDistribution {
            distribution: DistributionSpec::Triangular(TriangularDist::new(
                4_078_620_000.0,
                4_078_630_000.0,
                4_078_640_000.0,
                QuantityUnit::new(UnitKind::Second),
            )?),
        },
        units: QuantityUnit::new(UnitKind::Second),
        assumption_justification: Some(
            "Second researcher proposes triangular emphasis near mid-window; \
             alternative mathematical model, not an automatic replacement of UM-C"
                .into(),
        ),
        evidence_refs: vec!["EV-CALC-01".into()],
        originator: Some("researcher-B-synth".into()),
        hypothetical: true,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    // Preserve alternatives without selecting a winner
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-ALT-TIMING-SET".into(),
        quantity_id: "failure_window_model_choice".into(),
        uncertainty_kind: UncertaintyKind::Unspecified,
        representation: UncertaintyRepresentation::ModelAlternatives {
            alternatives: vec![
                ModelAlternative {
                    name: "uniform".into(),
                    model_id: "UM-C-UNIFORM-TIMING".into(),
                    notes: None,
                },
                ModelAlternative {
                    name: "triangular".into(),
                    model_id: "UM-D-TRIANGULAR-TIMING".into(),
                    notes: None,
                },
            ],
        },
        units: QuantityUnit::dimensionless("model_choice"),
        assumption_justification: None,
        evidence_refs: vec![],
        originator: None,
        hypothetical: true,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    // Model E: Instrument measurement uncertainty
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-E-INSTRUMENT-V".into(),
        quantity_id: "rail_voltage".into(),
        uncertainty_kind: UncertaintyKind::Aleatory,
        representation: UncertaintyRepresentation::ProbabilityDistribution {
            distribution: DistributionSpec::Normal(NormalDist::new(
                48.2,
                0.5,
                QuantityUnit::new(UnitKind::Volt),
            )?),
        },
        units: QuantityUnit::new(UnitKind::Volt),
        assumption_justification: Some(
            "Manufacturer states ±0.5 V as 1σ under logger conditions; \
             mathematical uncertainty separated from source credibility"
                .into(),
        ),
        evidence_refs: vec!["EV-MEAS-01".into()],
        originator: Some("metrology-synth".into()),
        hypothetical: false,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    // Model F: Shared calibration — provenance dependency, statistical unknown
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-F1-READING-A".into(),
        quantity_id: "rail_voltage_chA".into(),
        uncertainty_kind: UncertaintyKind::Mixed,
        representation: UncertaintyRepresentation::ProbabilityDistribution {
            distribution: DistributionSpec::Normal(NormalDist::new(
                48.2,
                0.5,
                QuantityUnit::new(UnitKind::Volt),
            )?),
        },
        units: QuantityUnit::new(UnitKind::Volt),
        assumption_justification: Some("Channel A reading under shared calibration".into()),
        evidence_refs: vec!["EV-MEAS-01".into()],
        originator: None,
        hypothetical: false,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-F2-READING-B".into(),
        quantity_id: "rail_voltage_chB".into(),
        uncertainty_kind: UncertaintyKind::Mixed,
        representation: UncertaintyRepresentation::ProbabilityDistribution {
            distribution: DistributionSpec::Normal(NormalDist::new(
                48.0,
                0.5,
                QuantityUnit::new(UnitKind::Volt),
            )?),
        },
        units: QuantityUnit::new(UnitKind::Volt),
        assumption_justification: Some("Channel B reading under shared calibration".into()),
        evidence_refs: vec!["EV-MEAS-01-CORR".into()],
        originator: None,
        hypothetical: false,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    cat.insert_dependency(DependencyDeclaration {
        schema_version: DEPENDENCY_SCHEMA_VERSION.into(),
        dependency_id: "DEP-F-SHARED-CAL".into(),
        quantity_a: "rail_voltage_chA".into(),
        quantity_b: "rail_voltage_chB".into(),
        kind: DependencyKind::ProvenanceDependency,
        statistical: Some(StatisticalRelation::UnknownDependence),
        shared_evidence_refs: vec!["SRC-INSTR-01".into()],
        notes: Some(
            "Shared calibration reference — provenance dependency recorded; \
             statistical dependence remains unspecified (no invented ρ)"
                .into(),
        ),
        digest: None,
    })?;

    // Model G: Physical constraint conflict — normal on mass with positivity
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-G-MASS-NORMAL".into(),
        quantity_id: "equipment_mass".into(),
        uncertainty_kind: UncertaintyKind::Aleatory,
        representation: UncertaintyRepresentation::ProbabilityDistribution {
            distribution: DistributionSpec::Normal(NormalDist::new(
                2.0,
                1.5,
                QuantityUnit::new(UnitKind::Kilogram),
            )?),
        },
        units: QuantityUnit::new(UnitKind::Kilogram),
        assumption_justification: Some(
            "Hypothetical normal on mass — support includes negatives (modeling conflict expected)"
                .into(),
        ),
        evidence_refs: vec![],
        originator: Some("modeler-synth".into()),
        hypothetical: true,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    cat.insert_constraint(AdmissibilityConstraint {
        schema_version: CONSTRAINT_SCHEMA_VERSION.into(),
        constraint_id: "CON-G-MASS-POSITIVE".into(),
        definition: ConstraintKind::Positive {
            quantity_id: "equipment_mass".into(),
        },
        notes: Some("Mass must be positive; do not silently truncate normal".into()),
        digest: None,
    })?;

    // Model H: Derived duration — start/end with unknown dependence
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-H-START".into(),
        quantity_id: "failure_start".into(),
        uncertainty_kind: UncertaintyKind::Epistemic,
        representation: UncertaintyRepresentation::ProbabilityDistribution {
            distribution: DistributionSpec::Uniform(UniformDist::new(
                4_078_620_000.0,
                4_078_630_000.0,
                QuantityUnit::new(UnitKind::Second),
            )?),
        },
        units: QuantityUnit::new(UnitKind::Second),
        assumption_justification: Some("Hypothetical uniform start".into()),
        evidence_refs: vec![],
        originator: None,
        hypothetical: true,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-H-END".into(),
        quantity_id: "failure_end".into(),
        uncertainty_kind: UncertaintyKind::Epistemic,
        representation: UncertaintyRepresentation::ProbabilityDistribution {
            distribution: DistributionSpec::Uniform(UniformDist::new(
                4_078_630_000.0,
                4_078_640_000.0,
                QuantityUnit::new(UnitKind::Second),
            )?),
        },
        units: QuantityUnit::new(UnitKind::Second),
        assumption_justification: Some("Hypothetical uniform end".into()),
        evidence_refs: vec![],
        originator: None,
        hypothetical: true,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    cat.insert_dependency(DependencyDeclaration {
        schema_version: DEPENDENCY_SCHEMA_VERSION.into(),
        dependency_id: "DEP-H-DURATION-UNKNOWN".into(),
        quantity_a: "failure_start".into(),
        quantity_b: "failure_end".into(),
        kind: DependencyKind::UnknownDependency,
        statistical: Some(StatisticalRelation::UnknownDependence),
        shared_evidence_refs: vec![],
        notes: Some(
            "Duration variance requires dependency information; unknown ≠ independence".into(),
        ),
        digest: None,
    })?;

    // Unweighted alternatives example
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-UNWEIGHTED-CAUSE".into(),
        quantity_id: "shutdown_cause_set".into(),
        uncertainty_kind: UncertaintyKind::Epistemic,
        representation: UncertaintyRepresentation::UnweightedAlternatives {
            alternatives: DiscreteAlternativeSet {
                labels: vec![
                    "ice_load".into(),
                    "human_error".into(),
                    "equipment_fault".into(),
                ],
                numeric_values: None,
                units: QuantityUnit::dimensionless("category"),
            },
        },
        units: QuantityUnit::dimensionless("category"),
        assumption_justification: None,
        evidence_refs: vec!["EV-HYP-01".into()],
        originator: None,
        hypothetical: true,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    // Explicit weighted discrete (separate)
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-WEIGHTED-MODE".into(),
        quantity_id: "operating_mode".into(),
        uncertainty_kind: UncertaintyKind::Aleatory,
        representation: UncertaintyRepresentation::WeightedAlternatives {
            distribution: DistributionSpec::DiscreteWeighted(DiscreteWeighted::from_probabilities(
                vec![
                    DiscreteOutcome {
                        label: "idle".into(),
                        value: Some(0.0),
                        probability: 0.25,
                    },
                    DiscreteOutcome {
                        label: "nominal".into(),
                        value: Some(1.0),
                        probability: 0.50,
                    },
                    DiscreteOutcome {
                        label: "peak".into(),
                        value: Some(2.0),
                        probability: 0.25,
                    },
                ],
                QuantityUnit::dimensionless("mode_code"),
            )?),
        },
        units: QuantityUnit::dimensionless("mode_code"),
        assumption_justification: Some(
            "Explicit weighted operating-mode model for synthetic bench".into(),
        ),
        evidence_refs: vec![],
        originator: None,
        hypothetical: true,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    // Revision example: revise uniform timing params
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-C-UNIFORM-TIMING-R1".into(),
        quantity_id: "failure_window".into(),
        uncertainty_kind: UncertaintyKind::Epistemic,
        representation: UncertaintyRepresentation::ProbabilityDistribution {
            distribution: DistributionSpec::Uniform(UniformDist::new(
                4_078_621_000.0,
                4_078_639_000.0,
                QuantityUnit::new(UnitKind::Second),
            )?),
        },
        units: QuantityUnit::new(UnitKind::Second),
        assumption_justification: Some(
            "Revised uniform window after excluding edge hours; original UM-C retained".into(),
        ),
        evidence_refs: vec!["EV-CALC-01".into()],
        originator: Some("researcher-A-synth".into()),
        hypothetical: true,
        revises: Some("UM-C-UNIFORM-TIMING".into()),
        revision_reason: Some("Narrowed support".into()),
        revision_id: Some("r1".into()),
        digest: None,
    })?;

    // Explicit independence example (distinct from unknown)
    cat.insert_dependency(DependencyDeclaration {
        schema_version: DEPENDENCY_SCHEMA_VERSION.into(),
        dependency_id: "DEP-INDEP-DEMO".into(),
        quantity_a: "operating_mode".into(),
        quantity_b: "failure_window".into(),
        kind: DependencyKind::StatisticalDependency,
        statistical: Some(StatisticalRelation::ExplicitIndependence),
        shared_evidence_refs: vec![],
        notes: Some("Synthetic explicit independence declaration for tests".into()),
        digest: None,
    })?;

    // Temperature absolute conversion demo interval
    let t_c = BoundedInterval::closed(-20.0, -10.0, QuantityUnit::new(UnitKind::CelsiusAbsolute))?;
    cat.insert_model(UncertaintyModel {
        schema_version: MODEL_SCHEMA_VERSION.into(),
        model_id: "UM-TEMP-C".into(),
        quantity_id: "ambient_temp_c".into(),
        uncertainty_kind: UncertaintyKind::Epistemic,
        representation: UncertaintyRepresentation::BoundedInterval { interval: t_c },
        units: QuantityUnit::new(UnitKind::CelsiusAbsolute),
        assumption_justification: Some(
            "Synthetic ambient temperature interval in °C absolute".into(),
        ),
        evidence_refs: vec![],
        originator: None,
        hypothetical: true,
        revises: None,
        revision_reason: None,
        revision_id: None,
        digest: None,
    })?;

    cat.with_digest()
}
