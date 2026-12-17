//! Allowlisted parameter targets and reviewed bindings (default-deny).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::config::{AgentPolicyConfig, ExperimentConfig};
use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::uncertainty::quantity::{Dimension, QuantityUnit, UnitKind};
use crate::uncertainty::UncertaintyCatalog;

pub const PARAM_REGISTRY_SCHEMA_VERSION: &str = "1.0.0";
pub const BINDING_SCHEMA_VERSION: &str = "1.0.0";

/// Explicitly allowlisted simulation parameter targets — no free-form paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterTargetId {
    /// `[[resources]]` matching resource_id — x_m
    ResourceCacheX,
    /// `[[resources]]` matching resource_id — y_m
    ResourceCacheY,
    /// Agent walk_speed_m_s (agent_id selector)
    AgentWalkSpeed,
    /// Resource initial_quantity (u64)
    ResourceInitialQuantity,
    /// Environment ambient_temperature_c
    AmbientTemperatureC,
    /// Informed agent's known_x_m (cache_expedition only)
    AgentKnownCacheX,
    /// Informed agent's known_y_m
    AgentKnownCacheY,
}

impl ParameterTargetId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ResourceCacheX => "resource_cache_x",
            Self::ResourceCacheY => "resource_cache_y",
            Self::AgentWalkSpeed => "agent_walk_speed",
            Self::ResourceInitialQuantity => "resource_initial_quantity",
            Self::AmbientTemperatureC => "ambient_temperature_c",
            Self::AgentKnownCacheX => "agent_known_cache_x",
            Self::AgentKnownCacheY => "agent_known_cache_y",
        }
    }

    pub fn dimension(self) -> Dimension {
        match self {
            Self::ResourceCacheX
            | Self::ResourceCacheY
            | Self::AgentKnownCacheX
            | Self::AgentKnownCacheY => Dimension::Length,
            Self::AgentWalkSpeed => Dimension::Speed,
            Self::ResourceInitialQuantity => Dimension::Dimensionless,
            Self::AmbientTemperatureC => Dimension::AbsoluteTemperature,
        }
    }

    pub fn unit_kind(self) -> UnitKind {
        match self {
            Self::ResourceCacheX
            | Self::ResourceCacheY
            | Self::AgentKnownCacheX
            | Self::AgentKnownCacheY => UnitKind::Metre,
            Self::AgentWalkSpeed => UnitKind::MetrePerSecond,
            Self::ResourceInitialQuantity => UnitKind::Dimensionless,
            Self::AmbientTemperatureC => UnitKind::CelsiusAbsolute,
        }
    }

    pub fn is_integer(self) -> bool {
        matches!(self, Self::ResourceInitialQuantity)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterTargetSpec {
    pub schema_version: String,
    pub target_id: ParameterTargetId,
    pub description: String,
    pub units: QuantityUnit,
    pub requires_resource_id: bool,
    pub requires_agent_id: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterRegistry {
    pub schema_version: String,
    pub targets: BTreeMap<String, ParameterTargetSpec>,
}

impl ParameterRegistry {
    pub fn get(&self, id: ParameterTargetId) -> Option<&ParameterTargetSpec> {
        self.targets.get(id.as_str())
    }

    pub fn require(&self, id: ParameterTargetId) -> Result<&ParameterTargetSpec> {
        self.get(id).ok_or_else(|| {
            NullwakeError::Validation(format!(
                "parameter target '{}' not in allowlist",
                id.as_str()
            ))
        })
    }
}

pub fn default_parameter_registry() -> ParameterRegistry {
    let specs = [
        ParameterTargetSpec {
            schema_version: PARAM_REGISTRY_SCHEMA_VERSION.into(),
            target_id: ParameterTargetId::ResourceCacheX,
            description: "Resource cache horizontal position x_m".into(),
            units: QuantityUnit::new(UnitKind::Metre),
            requires_resource_id: true,
            requires_agent_id: false,
        },
        ParameterTargetSpec {
            schema_version: PARAM_REGISTRY_SCHEMA_VERSION.into(),
            target_id: ParameterTargetId::ResourceCacheY,
            description: "Resource cache horizontal position y_m".into(),
            units: QuantityUnit::new(UnitKind::Metre),
            requires_resource_id: true,
            requires_agent_id: false,
        },
        ParameterTargetSpec {
            schema_version: PARAM_REGISTRY_SCHEMA_VERSION.into(),
            target_id: ParameterTargetId::AgentWalkSpeed,
            description: "Agent walk_speed_m_s".into(),
            units: QuantityUnit::new(UnitKind::MetrePerSecond),
            requires_resource_id: false,
            requires_agent_id: true,
        },
        ParameterTargetSpec {
            schema_version: PARAM_REGISTRY_SCHEMA_VERSION.into(),
            target_id: ParameterTargetId::ResourceInitialQuantity,
            description: "Resource initial_quantity (nonnegative integer)".into(),
            units: QuantityUnit::dimensionless("ration_count"),
            requires_resource_id: true,
            requires_agent_id: false,
        },
        ParameterTargetSpec {
            schema_version: PARAM_REGISTRY_SCHEMA_VERSION.into(),
            target_id: ParameterTargetId::AmbientTemperatureC,
            description: "Environment ambient_temperature_c".into(),
            units: QuantityUnit::new(UnitKind::CelsiusAbsolute),
            requires_resource_id: false,
            requires_agent_id: false,
        },
        ParameterTargetSpec {
            schema_version: PARAM_REGISTRY_SCHEMA_VERSION.into(),
            target_id: ParameterTargetId::AgentKnownCacheX,
            description: "Informed agent known_x_m (cache_expedition)".into(),
            units: QuantityUnit::new(UnitKind::Metre),
            requires_resource_id: false,
            requires_agent_id: true,
        },
        ParameterTargetSpec {
            schema_version: PARAM_REGISTRY_SCHEMA_VERSION.into(),
            target_id: ParameterTargetId::AgentKnownCacheY,
            description: "Informed agent known_y_m (cache_expedition)".into(),
            units: QuantityUnit::new(UnitKind::Metre),
            requires_resource_id: false,
            requires_agent_id: true,
        },
    ];
    let mut targets = BTreeMap::new();
    for s in specs {
        targets.insert(s.target_id.as_str().to_string(), s);
    }
    ParameterRegistry {
        schema_version: PARAM_REGISTRY_SCHEMA_VERSION.into(),
        targets,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindingReviewStatus {
    Reviewed {
        reviewer_identity: Option<String>,
        review_time_unix: Option<i64>,
        /// Explicit disclosure when no trust root / auth exists.
        trust_limitation: String,
    },
    Unreviewed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindingTransformation {
    Identity,
    UnitConversion { to: QuantityUnit },
    Affine { a: f64, b: f64 },
    CategoricalMap { mapping: BTreeMap<String, f64> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterBinding {
    pub schema_version: String,
    pub binding_id: String,
    pub uncertainty_model_id: String,
    pub uncertainty_model_digest: String,
    pub target_id: ParameterTargetId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    pub transformation: BindingTransformation,
    #[serde(default)]
    pub evidence_refs: Vec<String>,
    pub justification: String,
    pub review: BindingReviewStatus,
    #[serde(default)]
    pub constraint_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl ParameterBinding {
    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.digest = None;
        hash_json(&c)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn is_reviewed(&self) -> bool {
        matches!(self.review, BindingReviewStatus::Reviewed { .. })
    }

    pub fn validate_against(
        &self,
        registry: &ParameterRegistry,
        unc: &UncertaintyCatalog,
    ) -> Result<()> {
        registry.require(self.target_id)?;
        if self.justification.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "binding requires researcher justification".into(),
            ));
        }
        let model = unc.models.get(&self.uncertainty_model_id).ok_or_else(|| {
            NullwakeError::Validation(format!(
                "uncertainty model '{}' not found",
                self.uncertainty_model_id
            ))
        })?;
        let dig = model
            .digest
            .clone()
            .or_else(|| model.compute_digest().ok())
            .ok_or_else(|| NullwakeError::Validation("model digest unavailable".into()))?;
        if dig != self.uncertainty_model_digest {
            return Err(NullwakeError::Validation(format!(
                "binding model digest mismatch for '{}': binding={} model={}",
                self.uncertainty_model_id, self.uncertainty_model_digest, dig
            )));
        }
        let spec = registry.require(self.target_id)?;
        if spec.requires_resource_id
            && self
                .resource_id
                .as_ref()
                .map(|s| s.is_empty())
                .unwrap_or(true)
        {
            return Err(NullwakeError::Validation(format!(
                "target {} requires resource_id",
                self.target_id.as_str()
            )));
        }
        if spec.requires_agent_id && self.agent_id.as_ref().map(|s| s.is_empty()).unwrap_or(true) {
            return Err(NullwakeError::Validation(format!(
                "target {} requires agent_id",
                self.target_id.as_str()
            )));
        }
        // Units: model units must be compatible with target (or convertible via transform).
        let model_units = model.units.clone();
        match &self.transformation {
            BindingTransformation::Identity => {
                if model_units.dimension() != self.target_id.dimension()
                    && !(self.target_id == ParameterTargetId::ResourceInitialQuantity
                        && model_units.dimension() == Dimension::Dimensionless)
                {
                    return Err(NullwakeError::Validation(format!(
                        "identity binding dimension mismatch: model {:?} vs target {:?}",
                        model_units.dimension(),
                        self.target_id.dimension()
                    )));
                }
            }
            BindingTransformation::UnitConversion { to } => {
                model_units.require_compatible(to)?;
                if to.dimension() != self.target_id.dimension() {
                    return Err(NullwakeError::Validation(
                        "unit conversion target dimension mismatch".into(),
                    ));
                }
            }
            BindingTransformation::Affine { a, b } => {
                if !a.is_finite() || !b.is_finite() {
                    return Err(NullwakeError::Validation(
                        "affine transform coefficients must be finite".into(),
                    ));
                }
                if model_units.dimension() != self.target_id.dimension() {
                    return Err(NullwakeError::Validation(
                        "affine binding requires matching dimensions".into(),
                    ));
                }
            }
            BindingTransformation::CategoricalMap { mapping } => {
                if mapping.is_empty() {
                    return Err(NullwakeError::Validation(
                        "categorical map must be non-empty".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn require_executable(
        &self,
        registry: &ParameterRegistry,
        unc: &UncertaintyCatalog,
    ) -> Result<()> {
        self.validate_against(registry, unc)?;
        if !self.is_reviewed() {
            return Err(NullwakeError::Validation(format!(
                "binding '{}' is unreviewed; default-deny",
                self.binding_id
            )));
        }
        // Integrity: stored digest must match current content (transform/model/review fields).
        let computed = self.compute_digest()?;
        match &self.digest {
            Some(d) if d == &computed => Ok(()),
            Some(_) => Err(NullwakeError::Validation(format!(
                "binding '{}' digest mismatch — model/transform/review change invalidates approval integrity",
                self.binding_id
            ))),
            None => Err(NullwakeError::Validation(format!(
                "binding '{}' missing digest",
                self.binding_id
            ))),
        }
    }
}

/// Atomic multi-target update (all-or-nothing).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterBindingGroup {
    pub schema_version: String,
    pub group_id: String,
    pub member_binding_ids: Vec<String>,
    pub justification: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl ParameterBindingGroup {
    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.digest = None;
        hash_json(&c)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewedBindingRegistry {
    pub schema_version: String,
    pub bindings: BTreeMap<String, ParameterBinding>,
    pub groups: BTreeMap<String, ParameterBindingGroup>,
}

impl ReviewedBindingRegistry {
    pub fn new() -> Self {
        Self {
            schema_version: BINDING_SCHEMA_VERSION.into(),
            bindings: BTreeMap::new(),
            groups: BTreeMap::new(),
        }
    }

    pub fn insert_binding(&mut self, b: ParameterBinding) -> Result<()> {
        let b = b.with_digest()?;
        self.bindings.insert(b.binding_id.clone(), b);
        Ok(())
    }

    pub fn insert_group(&mut self, g: ParameterBindingGroup) -> Result<()> {
        for id in &g.member_binding_ids {
            if !self.bindings.contains_key(id) {
                return Err(NullwakeError::Validation(format!(
                    "binding group references missing binding '{id}'"
                )));
            }
        }
        let mut g = g;
        g.digest = Some(g.compute_digest()?);
        self.groups.insert(g.group_id.clone(), g);
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        hash_json(self)
    }
}

impl Default for ReviewedBindingRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParameterValue {
    Real(f64),
    Integer(u64),
    Label(String),
}

impl ParameterValue {
    pub fn as_f64(&self) -> Result<f64> {
        match self {
            Self::Real(v) => {
                if v.is_finite() {
                    Ok(*v)
                } else {
                    Err(NullwakeError::Validation(
                        "nonfinite parameter value rejected".into(),
                    ))
                }
            }
            Self::Integer(v) => Ok(*v as f64),
            Self::Label(_) => Err(NullwakeError::Validation(
                "label value cannot coerce to f64 without categorical map".into(),
            )),
        }
    }
}

/// Transform a raw model value into a simulator parameter value.
pub fn apply_transform(
    raw: f64,
    source_units: &QuantityUnit,
    transform: &BindingTransformation,
    target: ParameterTargetId,
) -> Result<ParameterValue> {
    if !raw.is_finite() {
        return Err(NullwakeError::Validation(
            "nonfinite raw value rejected".into(),
        ));
    }
    let v = match transform {
        BindingTransformation::Identity => raw,
        BindingTransformation::UnitConversion { to } => source_units.convert_value_to(raw, to)?,
        BindingTransformation::Affine { a, b } => a * raw + b,
        BindingTransformation::CategoricalMap { .. } => {
            return Err(NullwakeError::Validation(
                "categorical map requires label input; use apply_categorical".into(),
            ));
        }
    };
    if !v.is_finite() {
        return Err(NullwakeError::Validation(
            "transform produced nonfinite value".into(),
        ));
    }
    if target.is_integer() {
        if v < 0.0 || v.fract() != 0.0 {
            return Err(NullwakeError::Validation(format!(
                "integer parameter requires nonnegative integer, got {v}"
            )));
        }
        Ok(ParameterValue::Integer(v as u64))
    } else {
        Ok(ParameterValue::Real(v))
    }
}

pub fn apply_categorical(
    label: &str,
    transform: &BindingTransformation,
    target: ParameterTargetId,
) -> Result<ParameterValue> {
    match transform {
        BindingTransformation::CategoricalMap { mapping } => {
            let v = mapping.get(label).ok_or_else(|| {
                NullwakeError::Validation(format!("categorical label '{label}' not in map"))
            })?;
            apply_transform(
                *v,
                &QuantityUnit::dimensionless("cat"),
                &BindingTransformation::Identity,
                target,
            )
        }
        _ => Err(NullwakeError::Validation(
            "apply_categorical requires CategoricalMap".into(),
        )),
    }
}

fn resource_mut<'a>(
    cfg: &'a mut ExperimentConfig,
    resource_id: &str,
) -> Result<&'a mut crate::config::ResourceConfig> {
    cfg.resources
        .iter_mut()
        .find(|r| r.resource_id == resource_id)
        .ok_or_else(|| NullwakeError::Validation(format!("resource '{resource_id}' not in config")))
}

fn agent_mut<'a>(
    cfg: &'a mut ExperimentConfig,
    agent_id: &str,
) -> Result<&'a mut crate::config::AgentConfig> {
    cfg.agents
        .iter_mut()
        .find(|a| a.agent_id == agent_id)
        .ok_or_else(|| NullwakeError::Validation(format!("agent '{agent_id}' not in config")))
}

/// Apply a single target write. Does not validate review — caller must.
#[allow(clippy::neg_cmp_op_on_partial_ord)] // Intentional NaN-rejecting IEEE-754 guard
pub fn write_parameter(
    cfg: &mut ExperimentConfig,
    target: ParameterTargetId,
    resource_id: Option<&str>,
    agent_id: Option<&str>,
    value: &ParameterValue,
) -> Result<()> {
    match target {
        ParameterTargetId::ResourceCacheX => {
            let id = resource_id
                .ok_or_else(|| NullwakeError::Validation("resource_id required".into()))?;
            let r = resource_mut(cfg, id)?;
            r.x_m = value.as_f64()?;
        }
        ParameterTargetId::ResourceCacheY => {
            let id = resource_id
                .ok_or_else(|| NullwakeError::Validation("resource_id required".into()))?;
            let r = resource_mut(cfg, id)?;
            r.y_m = value.as_f64()?;
        }
        ParameterTargetId::ResourceInitialQuantity => {
            let id = resource_id
                .ok_or_else(|| NullwakeError::Validation("resource_id required".into()))?;
            let r = resource_mut(cfg, id)?;
            match value {
                ParameterValue::Integer(q) => r.initial_quantity = *q,
                ParameterValue::Real(v) if *v >= 0.0 && v.fract() == 0.0 => {
                    r.initial_quantity = *v as u64;
                }
                _ => {
                    return Err(NullwakeError::Validation(
                        "resource_initial_quantity requires nonnegative integer".into(),
                    ));
                }
            }
        }
        ParameterTargetId::AgentWalkSpeed => {
            let id =
                agent_id.ok_or_else(|| NullwakeError::Validation("agent_id required".into()))?;
            let a = agent_mut(cfg, id)?;
            let v = value.as_f64()?;
            if !(v > 0.0) {
                return Err(NullwakeError::Validation(
                    "walk_speed_m_s must be positive".into(),
                ));
            }
            a.walk_speed_m_s = v;
        }
        ParameterTargetId::AmbientTemperatureC => {
            cfg.environment.ambient_temperature_c = value.as_f64()?;
        }
        ParameterTargetId::AgentKnownCacheX => {
            let id =
                agent_id.ok_or_else(|| NullwakeError::Validation("agent_id required".into()))?;
            let a = agent_mut(cfg, id)?;
            match a.policy.as_mut() {
                Some(AgentPolicyConfig::CacheExpedition { known_x_m, .. }) => {
                    *known_x_m = Some(value.as_f64()?);
                }
                _ => {
                    return Err(NullwakeError::Validation(
                        "agent_known_cache_x requires cache_expedition policy".into(),
                    ));
                }
            }
        }
        ParameterTargetId::AgentKnownCacheY => {
            let id =
                agent_id.ok_or_else(|| NullwakeError::Validation("agent_id required".into()))?;
            let a = agent_mut(cfg, id)?;
            match a.policy.as_mut() {
                Some(AgentPolicyConfig::CacheExpedition { known_y_m, .. }) => {
                    *known_y_m = Some(value.as_f64()?);
                }
                _ => {
                    return Err(NullwakeError::Validation(
                        "agent_known_cache_y requires cache_expedition policy".into(),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Apply a map of (target, selectors, value). Detects conflicting writes to the same field.
pub fn apply_assignment(
    base: &ExperimentConfig,
    writes: &[(
        ParameterTargetId,
        Option<String>,
        Option<String>,
        ParameterValue,
    )],
) -> Result<ExperimentConfig> {
    let mut seen: BTreeSet<(ParameterTargetId, Option<String>, Option<String>)> = BTreeSet::new();
    for (t, r, a, _) in writes {
        let key = (*t, r.clone(), a.clone());
        if !seen.insert(key) {
            return Err(NullwakeError::Validation(format!(
                "conflicting writes to target {}",
                t.as_str()
            )));
        }
    }
    let mut cfg = base.clone();
    // Apply all-or-nothing: validate domain after full write via ExperimentConfig::validate.
    for (t, r, a, v) in writes {
        write_parameter(&mut cfg, *t, r.as_deref(), a.as_deref(), v)?;
    }
    cfg.validate()?;
    Ok(cfg)
}

/// Apply an atomic binding group: all members succeed or none apply.
pub fn apply_binding_group(
    base: &ExperimentConfig,
    group: &ParameterBindingGroup,
    registry: &ReviewedBindingRegistry,
    values: &BTreeMap<String, ParameterValue>,
) -> Result<ExperimentConfig> {
    let mut writes = Vec::new();
    for id in &group.member_binding_ids {
        let b = registry
            .bindings
            .get(id)
            .ok_or_else(|| NullwakeError::Validation(format!("missing binding '{id}' in group")))?;
        if !b.is_reviewed() {
            return Err(NullwakeError::Validation(format!(
                "group member '{id}' unreviewed"
            )));
        }
        let v = values.get(id).ok_or_else(|| {
            NullwakeError::Validation(format!("missing value for binding '{id}' in atomic group"))
        })?;
        writes.push((
            b.target_id,
            b.resource_id.clone(),
            b.agent_id.clone(),
            v.clone(),
        ));
    }
    apply_assignment(base, &writes)
}
