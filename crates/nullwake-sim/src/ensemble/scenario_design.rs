//! Scenario design modes A–D (deterministic sets, sweeps, factorial, probability-weighted).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::uncertainty::dependency::{DependencyKind, StatisticalRelation};
use crate::uncertainty::model::UncertaintyRepresentation;
use crate::uncertainty::UncertaintyCatalog;

use super::parameter_binding::{
    ParameterBinding, ParameterTargetId, ParameterValue, ReviewedBindingRegistry,
};
use super::sampling::{sample_distribution, DomainSampler, SamplingError, RNG_ALGORITHM_VERSION};

pub const SCENARIO_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    FailFast,
    CollectErrors,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioDesignMode {
    /// Mode A: researcher-supplied complete assignments (no probability).
    DeterministicSet,
    /// Mode B: explicit grid / sweep within bounds (no probability weights).
    BoundedSweep,
    /// Mode C: factorial levels (descriptive contrasts; not a random sample).
    Factorial,
    /// Mode D: probability-weighted sampling (requires joint model).
    ProbabilityWeighted,
    /// Explicit Cartesian exploration under unknown dependence — not probability-weighted.
    StructuralExploration,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioDesign {
    DeterministicSet {
        assignments: Vec<BTreeMap<String, ParameterValue>>,
    },
    BoundedSweep {
        /// binding_id → explicit values (researcher-constructed; not inferred from interval).
        levels: BTreeMap<String, Vec<ParameterValue>>,
    },
    Factorial {
        levels: BTreeMap<String, Vec<ParameterValue>>,
    },
    ProbabilityWeighted {
        master_seed: u64,
        sample_count: u64,
        /// binding_ids to sample; independence must be explicit when |ids|>1.
        binding_ids: Vec<String>,
    },
    StructuralExploration {
        levels: BTreeMap<String, Vec<ParameterValue>>,
        note: String,
    },
}

impl ScenarioDesign {
    pub fn mode(&self) -> ScenarioDesignMode {
        match self {
            Self::DeterministicSet { .. } => ScenarioDesignMode::DeterministicSet,
            Self::BoundedSweep { .. } => ScenarioDesignMode::BoundedSweep,
            Self::Factorial { .. } => ScenarioDesignMode::Factorial,
            Self::ProbabilityWeighted { .. } => ScenarioDesignMode::ProbabilityWeighted,
            Self::StructuralExploration { .. } => ScenarioDesignMode::StructuralExploration,
        }
    }

    pub fn allows_probability_interpretation(&self) -> bool {
        matches!(self, Self::ProbabilityWeighted { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioAssignment {
    pub schema_version: String,
    pub scenario_id: String,
    pub sample_index: Option<u64>,
    /// binding_id → value
    pub values: BTreeMap<String, ParameterValue>,
    /// Target writes expanded (for digests / conflict detection).
    pub writes: Vec<ScenarioWrite>,
    pub design_mode: ScenarioDesignMode,
    pub probability_weight: Option<f64>,
    pub structural_exploration: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignment_digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioWrite {
    pub binding_id: String,
    pub target_id: ParameterTargetId,
    pub resource_id: Option<String>,
    pub agent_id: Option<String>,
    pub value: ParameterValue,
}

impl ScenarioAssignment {
    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.assignment_digest = None;
        hash_json(&c)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.assignment_digest = Some(self.compute_digest()?);
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnsembleSpec {
    pub schema_version: String,
    pub ensemble_id: String,
    pub experimental_question: String,
    pub base_config_id: String,
    pub uncertainty_catalog_digest: String,
    pub binding_registry_digest: String,
    pub design: ScenarioDesign,
    pub binding_ids: Vec<String>,
    #[serde(default)]
    pub binding_group_ids: Vec<String>,
    pub execution_mode: ExecutionMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_catalog_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_catalog_digest: Option<String>,
}

fn cartesian(
    levels: &BTreeMap<String, Vec<ParameterValue>>,
) -> Vec<BTreeMap<String, ParameterValue>> {
    let keys: Vec<&String> = levels.keys().collect();
    if keys.is_empty() {
        return vec![BTreeMap::new()];
    }
    let mut acc = vec![BTreeMap::new()];
    for k in keys {
        let vals = &levels[k];
        let mut next = Vec::new();
        for partial in &acc {
            for v in vals {
                let mut p = partial.clone();
                p.insert(k.clone(), v.clone());
                next.push(p);
            }
        }
        acc = next;
    }
    acc
}

fn expand_writes(
    values: &BTreeMap<String, ParameterValue>,
    bindings: &ReviewedBindingRegistry,
) -> Result<Vec<ScenarioWrite>> {
    let mut writes = Vec::new();
    for (bid, val) in values {
        let b = bindings.bindings.get(bid).ok_or_else(|| {
            NullwakeError::Validation(format!("assignment references unknown binding '{bid}'"))
        })?;
        writes.push(ScenarioWrite {
            binding_id: bid.clone(),
            target_id: b.target_id,
            resource_id: b.resource_id.clone(),
            agent_id: b.agent_id.clone(),
            value: val.clone(),
        });
    }
    writes.sort_by(|a, b| a.binding_id.cmp(&b.binding_id));
    Ok(writes)
}

fn check_joint_sampling(
    binding_ids: &[String],
    bindings: &ReviewedBindingRegistry,
    unc: &UncertaintyCatalog,
) -> Result<()> {
    if binding_ids.len() <= 1 {
        return Ok(());
    }
    // Collect quantity_ids for models
    let mut qty: Vec<String> = Vec::new();
    for id in binding_ids {
        let b = bindings
            .bindings
            .get(id)
            .ok_or_else(|| NullwakeError::Validation(format!("unknown binding '{id}'")))?;
        let m = unc.models.get(&b.uncertainty_model_id).ok_or_else(|| {
            NullwakeError::Validation(format!("missing model {}", b.uncertainty_model_id))
        })?;
        qty.push(m.quantity_id.clone());
    }
    // Every unordered pair must have ExplicitIndependence (or DeterministicRelationship handled separately).
    for i in 0..qty.len() {
        for j in (i + 1)..qty.len() {
            let a = &qty[i];
            let b = &qty[j];
            let ok = unc.dependencies.values().any(|d| {
                let pair = (d.quantity_a.as_str() == a && d.quantity_b.as_str() == b)
                    || (d.quantity_a.as_str() == b && d.quantity_b.as_str() == a);
                pair && matches!(
                    d.statistical,
                    Some(StatisticalRelation::ExplicitIndependence)
                )
            });
            if !ok {
                // Check unknown / provenance-only → refuse
                let has_unknown = unc.dependencies.values().any(|d| {
                    let pair = (d.quantity_a.as_str() == a && d.quantity_b.as_str() == b)
                        || (d.quantity_a.as_str() == b && d.quantity_b.as_str() == a);
                    pair && (matches!(d.kind, DependencyKind::UnknownDependency)
                        || matches!(
                            d.statistical,
                            Some(StatisticalRelation::UnknownDependence) | None
                        ))
                });
                let _ = has_unknown;
                return Err(SamplingError::InsufficientJointDistribution {
                    reason: format!(
                        "probability-weighted joint sampling of '{a}' and '{b}' requires ExplicitIndependence (or a supported joint); unknown dependence is not independence"
                    ),
                }
                .into());
            }
        }
    }
    Ok(())
}

fn assert_sampleable(b: &ParameterBinding, unc: &UncertaintyCatalog) -> Result<()> {
    let m = unc.models.get(&b.uncertainty_model_id).ok_or_else(|| {
        NullwakeError::Validation(format!("missing model {}", b.uncertainty_model_id))
    })?;
    match &m.representation {
        UncertaintyRepresentation::ProbabilityDistribution { distribution }
        | UncertaintyRepresentation::WeightedAlternatives { distribution } => {
            distribution.validate()?;
            // Normal with physical constraints that conflict: refuse at sampling time if constraints say so.
            for cref in &b.constraint_refs {
                if let Some(c) = unc.constraints.get(cref) {
                    let ev = c.evaluate_model(m);
                    if matches!(
                        ev,
                        crate::uncertainty::constraint::ConstraintEval::DistributionSupportConflict { .. }
                    ) {
                        return Err(SamplingError::ConstraintConflict {
                            reason: format!(
                                "distribution support conflicts with constraint '{cref}'; no silent truncation"
                            ),
                        }
                        .into());
                    }
                }
            }
            Ok(())
        }
        other => Err(SamplingError::UnsupportedDistribution {
            reason: format!(
                "model {} representation not sampleable: {other:?}",
                m.model_id
            ),
        }
        .into()),
    }
}

/// Generate scenario assignments from a design. Order is canonical (sorted keys / indices).
pub fn generate_assignments(
    ensemble_id: &str,
    design: &ScenarioDesign,
    bindings: &ReviewedBindingRegistry,
    unc: &UncertaintyCatalog,
) -> Result<Vec<ScenarioAssignment>> {
    match design {
        ScenarioDesign::DeterministicSet { assignments } => {
            let mut out = Vec::new();
            for (i, vals) in assignments.iter().enumerate() {
                let writes = expand_writes(vals, bindings)?;
                out.push(
                    ScenarioAssignment {
                        schema_version: SCENARIO_SCHEMA_VERSION.into(),
                        scenario_id: format!("{ensemble_id}-det-{i:04}"),
                        sample_index: Some(i as u64),
                        values: vals.clone(),
                        writes,
                        design_mode: ScenarioDesignMode::DeterministicSet,
                        probability_weight: None,
                        structural_exploration: false,
                        assignment_digest: None,
                    }
                    .with_digest()?,
                );
            }
            Ok(out)
        }
        ScenarioDesign::BoundedSweep { levels }
        | ScenarioDesign::Factorial { levels }
        | ScenarioDesign::StructuralExploration { levels, .. } => {
            let mode = design.mode();
            let structural = matches!(design, ScenarioDesign::StructuralExploration { .. });
            let combos = cartesian(levels);
            let mut out = Vec::new();
            for (i, vals) in combos.into_iter().enumerate() {
                let writes = expand_writes(&vals, bindings)?;
                out.push(
                    ScenarioAssignment {
                        schema_version: SCENARIO_SCHEMA_VERSION.into(),
                        scenario_id: format!("{ensemble_id}-grid-{i:04}"),
                        sample_index: Some(i as u64),
                        values: vals,
                        writes,
                        design_mode: mode,
                        probability_weight: None,
                        structural_exploration: structural,
                        assignment_digest: None,
                    }
                    .with_digest()?,
                );
            }
            Ok(out)
        }
        ScenarioDesign::ProbabilityWeighted {
            master_seed,
            sample_count,
            binding_ids,
        } => {
            check_joint_sampling(binding_ids, bindings, unc)?;
            for id in binding_ids {
                let b = bindings
                    .bindings
                    .get(id)
                    .ok_or_else(|| NullwakeError::Validation(format!("unknown binding '{id}'")))?;
                if !b.is_reviewed() {
                    return Err(NullwakeError::Validation(format!(
                        "unreviewed binding '{id}' cannot sample"
                    )));
                }
                assert_sampleable(b, unc)?;
            }
            // Stable stream order: sorted binding ids (insertion order must not matter).
            let mut sorted_ids = binding_ids.clone();
            sorted_ids.sort();
            let mut out = Vec::new();
            for i in 0..*sample_count {
                let sampler = DomainSampler {
                    master_seed: *master_seed,
                    ensemble_id,
                    sample_index: i,
                };
                let mut vals = BTreeMap::new();
                for bid in &sorted_ids {
                    let b = &bindings.bindings[bid];
                    let m = &unc.models[&b.uncertainty_model_id];
                    let raw = sample_distribution(&sampler, bid, m)?;
                    let transformed = super::parameter_binding::apply_transform(
                        raw,
                        &m.units,
                        &b.transformation,
                        b.target_id,
                    )?;
                    vals.insert(bid.clone(), transformed);
                }
                let writes = expand_writes(&vals, bindings)?;
                let weight = 1.0 / (*sample_count as f64);
                out.push(
                    ScenarioAssignment {
                        schema_version: SCENARIO_SCHEMA_VERSION.into(),
                        scenario_id: format!("{ensemble_id}-pw-{i:04}"),
                        sample_index: Some(i),
                        values: vals,
                        writes,
                        design_mode: ScenarioDesignMode::ProbabilityWeighted,
                        probability_weight: Some(weight),
                        structural_exploration: false,
                        assignment_digest: None,
                    }
                    .with_digest()?,
                );
            }
            let _ = RNG_ALGORITHM_VERSION;
            Ok(out)
        }
    }
}

/// Refuse probability interpretation of non-probability designs.
pub fn require_probability_design(design: &ScenarioDesign) -> Result<()> {
    if design.allows_probability_interpretation() {
        Ok(())
    } else {
        Err(NullwakeError::Validation(
            "probability-weighted reporting refused: design is not ProbabilityWeighted (grids/factorials are not random samples)"
                .into(),
        ))
    }
}
