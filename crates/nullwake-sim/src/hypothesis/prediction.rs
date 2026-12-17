//! Typed prediction contracts and lock/revision lifecycle.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::uncertainty::quantity::QuantityUnit;

pub const PREDICTION_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PredictionStatus {
    Draft,
    Locked,
    Revised,
    Withdrawn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PredictionLockKind {
    /// Claimed committed before designated evaluation observations revealed.
    ProspectiveLocked,
    /// Authored knowing relevant observations were available.
    Retrospective,
    /// Modified after an earlier registration.
    RevisedPostHoc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservableKind {
    ResourceInitialQuantity,
    ResourceRemainingQuantity,
    SuccessfulAllocationOccurred,
    AllocationAgentId,
    CacheEmptyAtTime,
    AgentArrivalUnix,
    MessageDelivered,
    AcquisitionAttemptCount,
    AuthoredCategorical,
    AuthoredNumeric,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PredictionPredicate {
    EqualsNumeric {
        value: f64,
    },
    InInterval {
        lower: f64,
        upper: f64,
        closed: bool,
    },
    EqualsCategory {
        label: String,
    },
    EventOccurs,
    EventDoesNotOccur,
    EventOrder {
        before: String,
        after: String,
    },
    Unresolved {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Prediction {
    pub schema_version: String,
    pub prediction_id: String,
    pub hypothesis_id: String,
    pub observable: ObservableKind,
    pub predicate: PredictionPredicate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<QuantityUnit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporal_scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_scope: Option<String>,
    /// When set, observation must concern this resource identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_id: Option<String>,
    /// When set, observation must concern this subject / acquiring agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_id: Option<String>,
    #[serde(default)]
    pub observational_conditions: Vec<String>,
    #[serde(default)]
    pub uncertainty_assumptions: Vec<String>,
    /// `simulator_derived` | `authored` | `conditional`
    pub generation_method: String,
    pub status: PredictionStatus,
    pub lock_kind: PredictionLockKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revises: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl Prediction {
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // Intentional NaN-rejecting IEEE-754 guard
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != PREDICTION_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported prediction schema '{}'",
                self.schema_version
            )));
        }
        if self.prediction_id.trim().is_empty() || self.hypothesis_id.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "prediction_id and hypothesis_id required".into(),
            ));
        }
        if self.generation_method.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "generation_method required".into(),
            ));
        }
        match &self.predicate {
            PredictionPredicate::Unresolved { reason } if reason.trim().is_empty() => Err(
                NullwakeError::Validation("unresolved prediction requires reason".into()),
            ),
            PredictionPredicate::EqualsCategory { label } if label.trim().is_empty() => {
                Err(NullwakeError::Validation("empty category label".into()))
            }
            PredictionPredicate::InInterval { lower, upper, .. } if !(upper >= lower) => Err(
                NullwakeError::Validation("invalid prediction interval".into()),
            ),
            PredictionPredicate::EventDoesNotOccur => {
                if self.observational_conditions.is_empty() && self.temporal_scope.is_none() {
                    Err(NullwakeError::Validation(
                        "negative prediction requires defined scope (temporal or observational conditions)"
                            .into(),
                    ))
                } else {
                    Ok(())
                }
            }
            _ => Ok(()),
        }?;
        // Vague freeform not allowed as sole content — operational testability via typed fields.
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.digest = None;
        hash_json(&c)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.validate()?;
        self.digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn is_simulator_derived(&self) -> bool {
        self.generation_method == "simulator_derived"
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PredictionSet {
    pub schema_version: String,
    pub prediction_set_id: String,
    pub hypothesis_id: String,
    pub version: u32,
    pub lock_kind: PredictionLockKind,
    #[serde(default)]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analysis_snapshot_id: Option<String>,
    #[serde(default)]
    pub trust_limitation: String,
    pub predictions: BTreeMap<String, Prediction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revises_set: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl PredictionSet {
    pub fn validate(&self) -> Result<()> {
        if self.prediction_set_id.trim().is_empty() {
            return Err(NullwakeError::Validation("empty prediction_set_id".into()));
        }
        for p in self.predictions.values() {
            p.validate()?;
            if p.hypothesis_id != self.hypothesis_id {
                return Err(NullwakeError::Validation(format!(
                    "prediction {} hypothesis mismatch",
                    p.prediction_id
                )));
            }
        }
        let _ = (
            self.locked,
            matches!(self.lock_kind, PredictionLockKind::Retrospective),
        );
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.digest = None;
        hash_json(&c)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.validate()?;
        self.digest = Some(self.compute_digest()?);
        Ok(self)
    }
}

/// Lock a draft set as prospective (or mark retrospective). Immutable thereafter in place.
pub fn lock_prediction_set(
    mut set: PredictionSet,
    kind: PredictionLockKind,
    snapshot_id: impl Into<String>,
) -> Result<PredictionSet> {
    if set.locked {
        return Err(NullwakeError::Validation(format!(
            "prediction set '{}' already locked; revise instead of mutate",
            set.prediction_set_id
        )));
    }
    if matches!(kind, PredictionLockKind::ProspectiveLocked) {
        // Cannot upgrade retrospective content to prospective by re-lock of same set after facts known —
        // caller responsibility; we refuse if any prediction already marked retrospective.
        for p in set.predictions.values() {
            if matches!(
                p.lock_kind,
                PredictionLockKind::Retrospective | PredictionLockKind::RevisedPostHoc
            ) {
                return Err(NullwakeError::Validation(
                    "cannot prospectively lock a set containing retrospective/revised predictions"
                        .into(),
                ));
            }
        }
    }
    set.lock_kind = kind;
    set.locked = true;
    set.analysis_snapshot_id = Some(snapshot_id.into());
    if set.trust_limitation.trim().is_empty() {
        set.trust_limitation = "Local lock+digest establish snapshot consistency only; \
            no authenticated external timestamp proves analyst had not seen evidence."
            .into();
    }
    for p in set.predictions.values_mut() {
        p.status = PredictionStatus::Locked;
        p.lock_kind = kind;
        p.digest = None;
        *p = p.clone().with_digest()?;
    }
    set.with_digest()
}

/// Create a revised set; original remains unchanged (caller retains it).
pub fn revise_prediction(
    original_set: &PredictionSet,
    original_prediction_id: &str,
    mut new_pred: Prediction,
    reason: impl Into<String>,
) -> Result<PredictionSet> {
    if !original_set.locked {
        return Err(NullwakeError::Validation(
            "revise_prediction expects a locked original set".into(),
        ));
    }
    let orig = original_set
        .predictions
        .get(original_prediction_id)
        .ok_or_else(|| {
            NullwakeError::Validation(format!("missing prediction {original_prediction_id}"))
        })?;
    new_pred.revises = Some(orig.prediction_id.clone());
    new_pred.revision_reason = Some(reason.into());
    new_pred.lock_kind = PredictionLockKind::RevisedPostHoc;
    new_pred.status = PredictionStatus::Revised;
    // Cannot upgrade to ProspectiveLocked
    if matches!(new_pred.lock_kind, PredictionLockKind::ProspectiveLocked) {
        return Err(NullwakeError::Validation(
            "revised prediction cannot be prospective".into(),
        ));
    }
    new_pred = new_pred.with_digest()?;

    let mut preds = original_set.predictions.clone();
    // Keep original; add revised under new id
    preds.insert(new_pred.prediction_id.clone(), new_pred);

    PredictionSet {
        schema_version: PREDICTION_SCHEMA_VERSION.into(),
        prediction_set_id: format!(
            "{}-r{}",
            original_set.prediction_set_id,
            original_set.version + 1
        ),
        hypothesis_id: original_set.hypothesis_id.clone(),
        version: original_set.version + 1,
        lock_kind: PredictionLockKind::RevisedPostHoc,
        locked: true,
        analysis_snapshot_id: original_set.analysis_snapshot_id.clone(),
        trust_limitation: original_set.trust_limitation.clone(),
        predictions: preds,
        revises_set: Some(original_set.prediction_set_id.clone()),
        digest: None,
    }
    .with_digest()
}
