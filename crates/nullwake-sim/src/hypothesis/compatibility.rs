//! Conservative typed prediction ↔ evidence/observation compatibility.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::evidence::record::{EvidenceContent, EvidenceRecord, EvidenceRecordType};
use crate::evidence::time::TemporalQualifier;
use crate::evidence::unknown::FieldPresence;
use crate::uncertainty::quantity::QuantityUnit;

use super::prediction::{ObservableKind, Prediction, PredictionPredicate};
use super::prediction_binding::ExtractedObservation;

pub const COMPATIBILITY_SCHEMA_VERSION: &str = "1.0.0";

/// Compatibility means the evidence does not contradict the tested prediction
/// under declared assumptions — not that the hypothesis is true.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityResult {
    Compatible,
    Incompatible,
    PartiallyCompatible,
    NotTested,
    InsufficientContext,
    NotComparable,
    UnsupportedModel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompatibilityAssessment {
    pub schema_version: String,
    pub prediction_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_id: Option<String>,
    pub result: CompatibilityResult,
    pub explanation: String,
    #[serde(default)]
    pub checks: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub conditional_incompatibility: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComparisonObservation {
    pub observable: ObservableKind,
    pub subject_id: Option<String>,
    /// Resource identity when the observation concerns a shared resource.
    pub resource_id: Option<String>,
    /// True when the observation records an acquisition *attempt* (requested>0),
    /// distinct from a successful allocation.
    pub is_acquisition_attempt: bool,
    /// True when the observation records a *successful* allocation (allocated>0).
    pub is_successful_allocation: bool,
    pub numeric: Option<f64>,
    pub category: Option<String>,
    pub boolean: Option<bool>,
    pub units: Option<QuantityUnit>,
    pub temporal_scope: Option<String>,
    pub spatial_scope: Option<String>,
    pub observation_conditions: Vec<String>,
    pub approximate_time: bool,
    pub provenance_note: Option<String>,
    pub is_negative_finding: bool,
    pub is_missing_record: bool,
    pub detection_capability_known: bool,
}

impl ComparisonObservation {
    pub fn from_extracted(
        observable: ObservableKind,
        extracted: &ExtractedObservation,
        temporal_scope: Option<String>,
    ) -> Self {
        match extracted {
            ExtractedObservation::Numeric { value } => Self {
                observable,
                subject_id: None,
                resource_id: None,
                is_acquisition_attempt: false,
                is_successful_allocation: false,
                numeric: Some(*value),
                category: None,
                boolean: None,
                units: None,
                temporal_scope,
                spatial_scope: None,
                observation_conditions: vec![],
                approximate_time: false,
                provenance_note: Some("simulator_extracted".into()),
                is_negative_finding: false,
                is_missing_record: false,
                detection_capability_known: true,
            },
            ExtractedObservation::Boolean { value } => Self {
                observable,
                subject_id: None,
                resource_id: None,
                is_acquisition_attempt: false,
                is_successful_allocation: matches!(
                    observable,
                    ObservableKind::SuccessfulAllocationOccurred
                ) && *value,
                numeric: None,
                category: None,
                boolean: Some(*value),
                units: None,
                temporal_scope,
                spatial_scope: None,
                observation_conditions: vec![],
                approximate_time: false,
                provenance_note: Some("simulator_extracted".into()),
                is_negative_finding: false,
                is_missing_record: false,
                detection_capability_known: true,
            },
            ExtractedObservation::Category { label } => Self {
                observable,
                subject_id: None,
                resource_id: None,
                is_acquisition_attempt: false,
                is_successful_allocation: false,
                numeric: None,
                category: Some(label.clone()),
                boolean: None,
                units: None,
                temporal_scope,
                spatial_scope: None,
                observation_conditions: vec![],
                approximate_time: false,
                provenance_note: Some("simulator_extracted".into()),
                is_negative_finding: false,
                is_missing_record: false,
                detection_capability_known: true,
            },
            ExtractedObservation::Missing { reason } => Self {
                observable,
                subject_id: None,
                resource_id: None,
                is_acquisition_attempt: false,
                is_successful_allocation: false,
                numeric: None,
                category: None,
                boolean: None,
                units: None,
                temporal_scope,
                spatial_scope: None,
                observation_conditions: vec![],
                approximate_time: false,
                provenance_note: Some(reason.clone()),
                is_negative_finding: false,
                is_missing_record: true,
                detection_capability_known: true,
            },
        }
    }
}

pub fn compare_prediction_to_observation(
    prediction: &Prediction,
    observation: Option<&ComparisonObservation>,
) -> Result<CompatibilityAssessment> {
    prediction.validate()?;

    if matches!(prediction.predicate, PredictionPredicate::Unresolved { .. }) {
        return Ok(assess(
            prediction,
            None,
            CompatibilityResult::UnsupportedModel,
            "prediction marked unresolved — model insufficient",
            vec!["predicate=unresolved".into()],
            vec![],
            false,
        ));
    }

    let Some(obs) = observation else {
        return Ok(assess(
            prediction,
            None,
            CompatibilityResult::NotTested,
            "no observation available; missing evidence is not negative evidence",
            vec!["observation_available=false".into()],
            vec![],
            false,
        ));
    };

    if obs.is_missing_record {
        return Ok(assess(
            prediction,
            Some(obs),
            CompatibilityResult::NotTested,
            "documentation gap / missing record — not treated as contradiction",
            vec!["observation_kind=missing_record".into()],
            vec![],
            false,
        ));
    }

    let mut checks = Vec::new();

    // Empty-cache must never be read as an acquisition event (even before identity match).
    if matches!(
        prediction.observable,
        ObservableKind::SuccessfulAllocationOccurred | ObservableKind::AcquisitionAttemptCount
    ) && matches!(obs.observable, ObservableKind::CacheEmptyAtTime)
    {
        checks.push("empty_cache_not_acquisition".into());
        return Ok(assess(
            prediction,
            Some(obs),
            CompatibilityResult::NotComparable,
            "empty-cache observation does not imply an acquisition event",
            checks,
            vec![],
            false,
        ));
    }

    if obs.observable != prediction.observable {
        checks.push(format!(
            "observable_mismatch: pred={:?} obs={:?}",
            prediction.observable, obs.observable
        ));
        return Ok(assess(
            prediction,
            Some(obs),
            CompatibilityResult::NotComparable,
            "observable identity mismatch",
            checks,
            vec![],
            false,
        ));
    }
    checks.push("observable_identity=ok".into());

    // Resource identity
    if let Some(pr) = &prediction.resource_id {
        match &obs.resource_id {
            None => {
                checks.push("resource_id=obs_missing".into());
                return Ok(assess(
                    prediction,
                    Some(obs),
                    CompatibilityResult::InsufficientContext,
                    "prediction declares resource_id; observation lacks resource identity",
                    checks,
                    vec![],
                    false,
                ));
            }
            Some(or) if or != pr => {
                checks.push(format!("resource_mismatch: pred={pr} obs={or}"));
                return Ok(assess(
                    prediction,
                    Some(obs),
                    CompatibilityResult::NotComparable,
                    "observation concerns a different resource — not treated as contradiction",
                    checks,
                    vec![],
                    false,
                ));
            }
            Some(_) => checks.push("resource_id=ok".into()),
        }
    }

    // Subject / acquiring agent
    if let Some(ps) = &prediction.subject_id {
        match &obs.subject_id {
            None => {
                checks.push("subject_id=obs_missing".into());
                return Ok(assess(
                    prediction,
                    Some(obs),
                    CompatibilityResult::InsufficientContext,
                    "prediction declares subject_id; observation lacks subject",
                    checks,
                    vec![],
                    false,
                ));
            }
            Some(os) if os != ps => {
                checks.push(format!("subject_mismatch: pred={ps} obs={os}"));
                return Ok(assess(
                    prediction,
                    Some(obs),
                    CompatibilityResult::NotComparable,
                    "observation concerns a different subject/agent",
                    checks,
                    vec![],
                    false,
                ));
            }
            Some(_) => checks.push("subject_id=ok".into()),
        }
    }

    if let (Some(pu), Some(ou)) = (&prediction.units, &obs.units) {
        if pu != ou {
            checks.push(format!("units_mismatch: pred={pu:?} obs={ou:?}"));
            return Ok(assess(
                prediction,
                Some(obs),
                CompatibilityResult::NotComparable,
                "measurement units incompatible",
                checks,
                vec![],
                false,
            ));
        }
        checks.push("units=ok".into());
    } else if prediction.units.is_some() && obs.units.is_none() {
        checks.push("units=obs_missing".into());
        return Ok(assess(
            prediction,
            Some(obs),
            CompatibilityResult::InsufficientContext,
            "prediction declares units; observation lacks units",
            checks,
            vec![],
            false,
        ));
    }

    if let Some(pt) = &prediction.temporal_scope {
        match &obs.temporal_scope {
            None => {
                checks.push("temporal_scope=obs_missing".into());
                return Ok(assess(
                    prediction,
                    Some(obs),
                    CompatibilityResult::InsufficientContext,
                    "prediction has temporal scope; observation lacks time context",
                    checks,
                    vec![],
                    false,
                ));
            }
            Some(ot) => {
                if obs.approximate_time && !scopes_overlap(pt, ot) {
                    checks.push(format!("temporal_approx_retained: pred={pt} obs={ot}"));
                    return Ok(assess(
                        prediction,
                        Some(obs),
                        CompatibilityResult::InsufficientContext,
                        "approximate observation time not collapsed to exact point for comparison",
                        checks,
                        vec!["temporal_uncertainty".into()],
                        false,
                    ));
                }
                if !scopes_overlap(pt, ot) {
                    checks.push(format!("temporal_mismatch: pred={pt} obs={ot}"));
                    return Ok(assess(
                        prediction,
                        Some(obs),
                        CompatibilityResult::NotComparable,
                        "event outside prediction time window — not treated as contradiction",
                        checks,
                        vec![],
                        false,
                    ));
                }
                checks.push("temporal_scope=ok".into());
            }
        }
    }

    if let Some(ps) = &prediction.spatial_scope {
        match &obs.spatial_scope {
            None => {
                checks.push("spatial_scope=obs_missing".into());
                return Ok(assess(
                    prediction,
                    Some(obs),
                    CompatibilityResult::InsufficientContext,
                    "prediction has spatial scope; observation lacks location context",
                    checks,
                    vec![],
                    false,
                ));
            }
            Some(os) if !scopes_overlap(ps, os) => {
                checks.push(format!("spatial_mismatch: pred={ps} obs={os}"));
                return Ok(assess(
                    prediction,
                    Some(obs),
                    CompatibilityResult::NotComparable,
                    "spatial scopes do not overlap",
                    checks,
                    vec![],
                    false,
                ));
            }
            Some(_) => checks.push("spatial_scope=ok".into()),
        }
    }

    if matches!(prediction.predicate, PredictionPredicate::EventDoesNotOccur)
        || obs.is_negative_finding
    {
        if prediction.observational_conditions.is_empty()
            && obs.observation_conditions.is_empty()
            && prediction.temporal_scope.is_none()
        {
            return Ok(assess(
                prediction,
                Some(obs),
                CompatibilityResult::InsufficientContext,
                "negative prediction/finding lacks documented search/observation scope",
                checks,
                vec![],
                false,
            ));
        }
        if obs.is_negative_finding && !obs.detection_capability_known {
            return Ok(assess(
                prediction,
                Some(obs),
                CompatibilityResult::InsufficientContext,
                "detection capability unknown — no detection-probability inference in M6D",
                checks,
                vec!["detection_capability_unknown".into()],
                false,
            ));
        }
    }

    let (result, detail) = match &prediction.predicate {
        PredictionPredicate::EqualsNumeric { value } => match obs.numeric {
            Some(n) if (n - *value).abs() < 1e-9 => (
                CompatibilityResult::Compatible,
                format!("numeric {n} == {value}"),
            ),
            Some(n) => (
                CompatibilityResult::Incompatible,
                format!("numeric {n} != {value}"),
            ),
            None => (
                CompatibilityResult::InsufficientContext,
                "numeric observation missing".into(),
            ),
        },
        PredictionPredicate::InInterval {
            lower,
            upper,
            closed,
        } => match obs.numeric {
            Some(n) => {
                let ok = if *closed {
                    n >= *lower && n <= *upper
                } else {
                    n > *lower && n < *upper
                };
                if ok {
                    (
                        CompatibilityResult::Compatible,
                        format!("numeric {n} in interval"),
                    )
                } else {
                    (
                        CompatibilityResult::Incompatible,
                        format!("numeric {n} outside interval"),
                    )
                }
            }
            None => (
                CompatibilityResult::InsufficientContext,
                "numeric observation missing".into(),
            ),
        },
        PredictionPredicate::EqualsCategory { label } => match &obs.category {
            Some(c) if c == label => (
                CompatibilityResult::Compatible,
                format!("category '{c}' matches"),
            ),
            Some(c) => (
                CompatibilityResult::Incompatible,
                format!("category '{c}' != '{label}'"),
            ),
            None => (
                CompatibilityResult::InsufficientContext,
                "category observation missing".into(),
            ),
        },
        PredictionPredicate::EventOccurs => match obs.boolean {
            Some(true) => (CompatibilityResult::Compatible, "event observed".into()),
            Some(false) => (
                CompatibilityResult::Incompatible,
                "event did not occur".into(),
            ),
            None => (
                CompatibilityResult::InsufficientContext,
                "event boolean missing".into(),
            ),
        },
        PredictionPredicate::EventDoesNotOccur => match obs.boolean {
            Some(false) => (
                CompatibilityResult::Compatible,
                "non-occurrence within documented scope".into(),
            ),
            Some(true) => (
                CompatibilityResult::Incompatible,
                "event occurred contrary to negative prediction".into(),
            ),
            None if obs.is_negative_finding => (
                CompatibilityResult::Compatible,
                "documented negative finding within scope".into(),
            ),
            None => (
                CompatibilityResult::InsufficientContext,
                "non-occurrence not established".into(),
            ),
        },
        PredictionPredicate::EventOrder { before, after } => {
            let _ = (before, after);
            (
                CompatibilityResult::InsufficientContext,
                "event-order comparison requires structured ordered observations".into(),
            )
        }
        PredictionPredicate::Unresolved { reason } => {
            (CompatibilityResult::UnsupportedModel, reason.clone())
        }
    };
    checks.push(format!("predicate={detail}"));

    let conditional = matches!(result, CompatibilityResult::Incompatible);
    let deps = if conditional {
        prediction.uncertainty_assumptions.clone()
    } else {
        vec![]
    };

    Ok(assess(
        prediction,
        Some(obs),
        result,
        detail,
        checks,
        deps,
        conditional,
    ))
}

fn assess(
    prediction: &Prediction,
    obs: Option<&ComparisonObservation>,
    result: CompatibilityResult,
    explanation: impl Into<String>,
    checks: Vec<String>,
    dependencies: Vec<String>,
    conditional_incompatibility: bool,
) -> CompatibilityAssessment {
    let evidence_id = obs.and_then(|o| {
        o.provenance_note.as_ref().and_then(|n| {
            n.strip_prefix("evidence:")
                .map(|s| s.to_string())
                .or_else(|| {
                    if n.starts_with("EVID-") {
                        Some(n.clone())
                    } else {
                        None
                    }
                })
        })
    });
    CompatibilityAssessment {
        schema_version: COMPATIBILITY_SCHEMA_VERSION.into(),
        prediction_id: prediction.prediction_id.clone(),
        evidence_id,
        result,
        explanation: explanation.into(),
        checks,
        dependencies,
        conditional_incompatibility,
    }
}

fn scopes_overlap(a: &str, b: &str) -> bool {
    a == b || a.contains(b) || b.contains(a)
}

pub fn observation_from_evidence(
    evidence: &EvidenceRecord,
    observable: ObservableKind,
    subject_id: Option<String>,
) -> Result<ComparisonObservation> {
    let is_missing = matches!(evidence.record_type, EvidenceRecordType::DocumentaryGap)
        || matches!(
            &evidence.content,
            EvidenceContent::Empty {
                reason: FieldPresence::NotRecorded { .. }
                    | FieldPresence::SourceUnavailable { .. }
                    | FieldPresence::Unknown { .. }
            }
        );

    let is_negative = matches!(evidence.record_type, EvidenceRecordType::NegativeFinding);

    let mut resource_id = None;
    let mut is_attempt = false;
    let mut is_success = false;
    let (numeric, category, boolean) = match &evidence.content {
        EvidenceContent::Measurement { value, .. } => (Some(*value), None, None),
        EvidenceContent::Structured { fields } => {
            let mut n = None;
            let mut c = None;
            let mut b = None;
            for (k, v) in fields {
                match k.as_str() {
                    "value" | "quantity" | "numeric" => {
                        if let Ok(x) = v.parse::<f64>() {
                            n = Some(x);
                        }
                    }
                    "category" | "label" | "agent_id" => c = Some(v.clone()),
                    "resource_id" => resource_id = Some(v.clone()),
                    "occurred" | "boolean" | "empty" => {
                        b = Some(v == "true" || v == "1" || v == "yes" || v == "empty");
                    }
                    "successful_allocation" => {
                        let ok = v == "true" || v == "1" || v == "yes";
                        b = Some(ok);
                        is_success = ok;
                    }
                    "acquisition_attempt" => {
                        is_attempt = v == "true" || v == "1" || v == "yes";
                    }
                    "allocated_quantity" => {
                        if let Ok(x) = v.parse::<f64>() {
                            if x > 0.0 {
                                is_success = true;
                                b = Some(true);
                            }
                        }
                    }
                    "requested_quantity" => {
                        if let Ok(x) = v.parse::<f64>() {
                            if x > 0.0 {
                                is_attempt = true;
                            }
                        }
                    }
                    _ => {}
                }
            }
            (n, c, b)
        }
        EvidenceContent::Empty {
            reason: FieldPresence::NegativeObservation { .. },
        } => (None, None, Some(false)),
        EvidenceContent::Text { .. } | EvidenceContent::Empty { .. } => (None, None, None),
    };

    let subject = subject_id.clone().or_else(|| {
        // Prefer agent_id from structured fields already captured as category
        category.clone().filter(|_| {
            matches!(
                observable,
                ObservableKind::SuccessfulAllocationOccurred
                    | ObservableKind::AllocationAgentId
                    | ObservableKind::AcquisitionAttemptCount
            )
        })
    });

    let mut conditions = Vec::new();
    if let Some(m) = &evidence.collection_method {
        conditions.push(m.clone());
    }
    if let EvidenceContent::Empty {
        reason:
            FieldPresence::NegativeObservation {
                observational_context,
                ..
            },
    } = &evidence.content
    {
        conditions.push(observational_context.clone());
    }

    let (temporal_scope, approximate_time) = match &evidence.event_time {
        FieldPresence::Known(t) => (Some(format_temporal(t)), is_approx_temporal(t)),
        FieldPresence::Approximate { value, .. } => (Some(format_temporal(value)), true),
        _ => (None, false),
    };

    let spatial_scope = match &evidence.location {
        FieldPresence::Known(loc) | FieldPresence::Approximate { value: loc, .. } => {
            Some(format!("{loc:?}"))
        }
        _ => None,
    };

    let detection_capability_known = if is_negative {
        evidence.collection_method.is_some()
            && evidence
                .uncertainty_notes
                .as_ref()
                .map(|s| !s.to_lowercase().contains("detection capability unknown"))
                .unwrap_or(true)
    } else {
        true
    };

    Ok(ComparisonObservation {
        observable,
        subject_id: subject,
        resource_id,
        is_acquisition_attempt: is_attempt,
        is_successful_allocation: is_success,
        numeric,
        category,
        boolean,
        units: None,
        temporal_scope,
        spatial_scope,
        observation_conditions: conditions,
        approximate_time,
        provenance_note: Some(format!("evidence:{}", evidence.evidence_id)),
        is_negative_finding: is_negative,
        is_missing_record: is_missing,
        detection_capability_known,
    })
}

fn format_temporal(t: &TemporalQualifier) -> String {
    match t {
        TemporalQualifier::Exact { instant } => {
            format!("T={}", instant.epoch_seconds)
        }
        TemporalQualifier::ExactCalendarDate { date } => {
            format!("date={}", date.to_iso8601())
        }
        TemporalQualifier::BoundedInterval {
            start,
            end_inclusive,
        } => format!("T={}..{}", start.epoch_seconds, end_inclusive.epoch_seconds),
        TemporalQualifier::Approximate { description, .. } => description.clone(),
        other => format!("{other:?}"),
    }
}

fn is_approx_temporal(t: &TemporalQualifier) -> bool {
    !matches!(
        t,
        TemporalQualifier::Exact { .. } | TemporalQualifier::ExactCalendarDate { .. }
    )
}

pub fn reject_unweighted_likelihood_claim(claim: &str) -> Result<()> {
    let lower = claim.to_lowercase();
    if lower.contains("likelihood")
        || lower.contains("posterior")
        || lower.contains("probability of hypothesis")
        || lower.contains("bayes")
    {
        return Err(NullwakeError::Validation(format!(
            "probability/likelihood claim rejected in M6D: '{claim}'"
        )));
    }
    Ok(())
}
