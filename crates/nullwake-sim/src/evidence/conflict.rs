//! Conservative, deterministic conflict detection for structured claims.
//!
//! Do not invent a contradiction if comparison is impossible.
//! Do not automatically choose a winner.
//! Differing measurements are not contradictions without compatible units,
//! conditions, time, location, subject, and non-overlapping uncertainty.
//!
//! Freeform notes are never interpreted as structured comparison context.

use serde::{Deserialize, Serialize};

use super::claim::{Claim, ClaimValue};
use super::space::LocationQualifier;
use super::time::TemporalQualifier;
use super::unknown::FieldPresence;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonMethod {
    ExclusiveCategorical,
    CompatibleMeasurement,
    MutuallyExclusiveTemporalBounds,
    BooleanPresenceScope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictClassification {
    Contradiction,
    Compatible,
    NotComparable,
    InsufficientContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonOutcome {
    Contradiction,
    Compatible,
    NotComparable,
    InsufficientContext,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConflictReport {
    pub claim_a: String,
    pub claim_b: String,
    pub method: ComparisonMethod,
    pub classification: ConflictClassification,
    pub outcome: ComparisonOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    pub explanation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unresolved_limitations: Option<String>,
}

/// Compare two claims conservatively.
pub fn compare_claims(a: &Claim, b: &Claim) -> ConflictReport {
    if !a.same_comparison_key(b) {
        return report(
            a,
            b,
            ComparisonMethod::ExclusiveCategorical,
            ConflictClassification::NotComparable,
            ComparisonOutcome::NotComparable,
            "different subject or context",
            Some("claims must share subject and context for structured comparison".into()),
        );
    }

    match (&a.value, &b.value) {
        (
            ClaimValue::Categorical {
                value: va,
                exclusive: ea,
            },
            ClaimValue::Categorical {
                value: vb,
                exclusive: eb,
            },
        ) => compare_categorical(a, b, va, *ea, vb, *eb),
        (
            ClaimValue::Number {
                value: va,
                units: ua,
                uncertainty_absolute: ua_unc,
            },
            ClaimValue::Number {
                value: vb,
                units: ub,
                uncertainty_absolute: ub_unc,
            },
        ) => compare_measurements(a, b, *va, ua, *ua_unc, *vb, ub, *ub_unc),
        (ClaimValue::Temporal { qualifier: ta }, ClaimValue::Temporal { qualifier: tb }) => {
            compare_temporal(a, b, ta, tb)
        }
        (
            ClaimValue::Boolean {
                value: va,
                scope: sa,
            },
            ClaimValue::Boolean {
                value: vb,
                scope: sb,
            },
        ) => {
            if sa != sb {
                return report(
                    a,
                    b,
                    ComparisonMethod::BooleanPresenceScope,
                    ConflictClassification::NotComparable,
                    ComparisonOutcome::NotComparable,
                    "boolean scopes differ",
                    Some("presence/absence claims require identical scope".into()),
                );
            }
            if va == vb {
                report(
                    a,
                    b,
                    ComparisonMethod::BooleanPresenceScope,
                    ConflictClassification::Compatible,
                    ComparisonOutcome::Compatible,
                    "boolean values agree within scope",
                    None,
                )
            } else {
                report(
                    a,
                    b,
                    ComparisonMethod::BooleanPresenceScope,
                    ConflictClassification::Contradiction,
                    ComparisonOutcome::Contradiction,
                    &format!("positive vs negative claim over scope '{sa}'"),
                    None,
                )
            }
        }
        (ClaimValue::Unknown { .. }, _) | (_, ClaimValue::Unknown { .. }) => report(
            a,
            b,
            ComparisonMethod::ExclusiveCategorical,
            ConflictClassification::InsufficientContext,
            ComparisonOutcome::InsufficientContext,
            "one or both claim values are unknown",
            None,
        ),
        _ => report(
            a,
            b,
            ComparisonMethod::ExclusiveCategorical,
            ConflictClassification::NotComparable,
            ComparisonOutcome::NotComparable,
            "value kinds are not comparable",
            Some("mixed claim value kinds require explicit bridging (out of scope for M6A)".into()),
        ),
    }
}

fn compare_categorical(
    a: &Claim,
    b: &Claim,
    va: &str,
    ea: bool,
    vb: &str,
    eb: bool,
) -> ConflictReport {
    if !(ea && eb) {
        return report(
            a,
            b,
            ComparisonMethod::ExclusiveCategorical,
            ConflictClassification::InsufficientContext,
            ComparisonOutcome::InsufficientContext,
            "one or both categorical values are not marked exclusive",
            None,
        );
    }
    // Mutually exclusive event times within same subject/context → not a contradiction
    if let (Some(ta), Some(tb)) = (a.time_qualifier.as_known(), b.time_qualifier.as_known()) {
        if let Some(true) = ta.mutually_exclusive_bounds(tb) {
            return report(
                a,
                b,
                ComparisonMethod::ExclusiveCategorical,
                ConflictClassification::Compatible,
                ComparisonOutcome::Compatible,
                "exclusive categories at mutually exclusive times — not a contradiction",
                Some("different event times do not automatically contradict".into()),
            );
        }
    }
    if va == vb {
        report(
            a,
            b,
            ComparisonMethod::ExclusiveCategorical,
            ConflictClassification::Compatible,
            ComparisonOutcome::Compatible,
            "exclusive categorical values match",
            None,
        )
    } else {
        report(
            a,
            b,
            ComparisonMethod::ExclusiveCategorical,
            ConflictClassification::Contradiction,
            ComparisonOutcome::Contradiction,
            &format!("exclusive categories differ: '{va}' vs '{vb}'"),
            None,
        )
    }
}

fn compare_measurements(
    a: &Claim,
    b: &Claim,
    va: f64,
    ua: &str,
    ua_unc: Option<f64>,
    vb: f64,
    ub: &str,
    ub_unc: Option<f64>,
) -> ConflictReport {
    if ua != ub {
        return report(
            a,
            b,
            ComparisonMethod::CompatibleMeasurement,
            ConflictClassification::NotComparable,
            ComparisonOutcome::NotComparable,
            &format!("units differ: '{ua}' vs '{ub}'"),
            Some("no unit conversion in M6A".into()),
        );
    }

    // Time first: mutually exclusive times are not contradictions.
    if let (Some(ta), Some(tb)) = (a.time_qualifier.as_known(), b.time_qualifier.as_known()) {
        if let Some(true) = ta.mutually_exclusive_bounds(tb) {
            return report(
                a,
                b,
                ComparisonMethod::CompatibleMeasurement,
                ConflictClassification::Compatible,
                ComparisonOutcome::Compatible,
                "measurements at mutually exclusive times — not a contradiction",
                Some("time-separated measurements of a changing quantity may both be valid".into()),
            );
        }
        // Both have temporal info that cannot be compared as bounds
        if ta.comparable_overlap(tb).is_none()
            && !matches!(
                (ta, tb),
                (
                    TemporalQualifier::Exact { .. } | TemporalQualifier::BoundedInterval { .. },
                    TemporalQualifier::Exact { .. } | TemporalQualifier::BoundedInterval { .. }
                )
            )
        {
            // fall through — may still compare values if conditions align
        }
    }

    // Structured location: incompatible known locations → not comparable
    match location_compatibility(&a.location_qualifier, &b.location_qualifier) {
        LocCompat::Incompatible => {
            return report(
                a,
                b,
                ComparisonMethod::CompatibleMeasurement,
                ConflictClassification::NotComparable,
                ComparisonOutcome::NotComparable,
                "structured locations are incompatible",
                Some(
                    "measurements at different stated locations are not compared as contradictions"
                        .into(),
                ),
            );
        }
        LocCompat::Insufficient => {
            // One known, one unknown — do not invent shared location
            if values_would_contradict(va, ua_unc, vb, ub_unc) {
                return report(
                    a,
                    b,
                    ComparisonMethod::CompatibleMeasurement,
                    ConflictClassification::InsufficientContext,
                    ComparisonOutcome::InsufficientContext,
                    "location presence differs; cannot confirm same measurement locus",
                    Some("freeform notes are not used to infer location".into()),
                );
            }
        }
        LocCompat::Compatible | LocCompat::BothUnknown => {}
    }

    // Structured measurement conditions only — never freeform_notes
    match (&a.measurement_conditions, &b.measurement_conditions) {
        (Some(ca), Some(cb)) if ca != cb => {
            return report(
                a,
                b,
                ComparisonMethod::CompatibleMeasurement,
                ConflictClassification::NotComparable,
                ComparisonOutcome::NotComparable,
                "structured measurement_conditions differ",
                Some("differing conditions are not automatic contradictions".into()),
            );
        }
        (Some(_), None) | (None, Some(_)) => {
            if values_would_contradict(va, ua_unc, vb, ub_unc) {
                return report(
                    a,
                    b,
                    ComparisonMethod::CompatibleMeasurement,
                    ConflictClassification::InsufficientContext,
                    ComparisonOutcome::InsufficientContext,
                    "measurement_conditions present on only one claim",
                    Some(
                        "conditions existing only in freeform_notes are ignored; \
                         structured measurement_conditions required for condition-sensitive comparison"
                            .into(),
                    ),
                );
            }
        }
        _ => {}
    }

    let ra = ua_unc.unwrap_or(0.0);
    let rb = ub_unc.unwrap_or(0.0);
    if ua_unc.is_none() || ub_unc.is_none() {
        if (va - vb).abs() > f64::EPSILON {
            return report(
                a,
                b,
                ComparisonMethod::CompatibleMeasurement,
                ConflictClassification::InsufficientContext,
                ComparisonOutcome::InsufficientContext,
                "values differ but uncertainty missing on one or both measurements",
                Some(
                    "do not classify as contradiction without uncertainty or explicit exclusive semantics"
                        .into(),
                ),
            );
        }
        return report(
            a,
            b,
            ComparisonMethod::CompatibleMeasurement,
            ConflictClassification::Compatible,
            ComparisonOutcome::Compatible,
            "measurement values match",
            None,
        );
    }

    // Overlapping uncertainty ranges → not automatically conflicting
    let a_lo = va - ra;
    let a_hi = va + ra;
    let b_lo = vb - rb;
    let b_hi = vb + rb;
    if a_hi < b_lo || b_hi < a_lo {
        report(
            a,
            b,
            ComparisonMethod::CompatibleMeasurement,
            ConflictClassification::Contradiction,
            ComparisonOutcome::Contradiction,
            &format!(
                "non-overlapping uncertainty ranges [{a_lo}, {a_hi}] vs [{b_lo}, {b_hi}] in {ua}"
            ),
            None,
        )
    } else {
        report(
            a,
            b,
            ComparisonMethod::CompatibleMeasurement,
            ConflictClassification::Compatible,
            ComparisonOutcome::Compatible,
            "uncertainty ranges overlap — not classified as contradiction",
            None,
        )
    }
}

fn values_would_contradict(va: f64, ua_unc: Option<f64>, vb: f64, ub_unc: Option<f64>) -> bool {
    match (ua_unc, ub_unc) {
        (Some(ra), Some(rb)) => {
            let a_lo = va - ra;
            let a_hi = va + ra;
            let b_lo = vb - rb;
            let b_hi = vb + rb;
            a_hi < b_lo || b_hi < a_lo
        }
        _ => (va - vb).abs() > f64::EPSILON,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocCompat {
    Compatible,
    BothUnknown,
    Incompatible,
    Insufficient,
}

fn location_compatibility(
    a: &FieldPresence<LocationQualifier>,
    b: &FieldPresence<LocationQualifier>,
) -> LocCompat {
    match (a.as_known(), b.as_known()) {
        (None, None) => LocCompat::BothUnknown,
        (Some(_), None) | (None, Some(_)) => LocCompat::Insufficient,
        (Some(la), Some(lb)) => {
            if locations_structurally_compatible(la, lb) {
                LocCompat::Compatible
            } else {
                LocCompat::Incompatible
            }
        }
    }
}

fn locations_structurally_compatible(a: &LocationQualifier, b: &LocationQualifier) -> bool {
    match (a, b) {
        (
            LocationQualifier::Exact {
                x: ax,
                y: ay,
                z: az,
                crs: ac,
                units: au,
            },
            LocationQualifier::Exact {
                x: bx,
                y: by,
                z: bz,
                crs: bc,
                units: bu,
            },
        ) => ac == bc && au == bu && ax == bx && ay == by && az == bz,
        (
            LocationQualifier::NamedUnresolved { name: na, .. },
            LocationQualifier::NamedUnresolved { name: nb, .. },
        ) => na == nb,
        (
            LocationQualifier::BoundedRegion {
                min_x: ax0,
                max_x: ax1,
                min_y: ay0,
                max_y: ay1,
                crs: ac,
                units: au,
                ..
            },
            LocationQualifier::BoundedRegion {
                min_x: bx0,
                max_x: bx1,
                min_y: by0,
                max_y: by1,
                crs: bc,
                units: bu,
                ..
            },
        ) => ac == bc && au == bu && !(ax1 < bx0 || bx1 < ax0 || ay1 < by0 || by1 < ay0),
        (
            LocationQualifier::Approximate {
                description: da, ..
            },
            LocationQualifier::Approximate {
                description: db, ..
            },
        ) => da == db,
        (LocationQualifier::Unknown { .. }, LocationQualifier::Unknown { .. }) => true,
        // Mixed structured kinds without an explicit bridge
        _ => false,
    }
}

fn compare_temporal(
    a: &Claim,
    b: &Claim,
    ta: &TemporalQualifier,
    tb: &TemporalQualifier,
) -> ConflictReport {
    match ta.mutually_exclusive_bounds(tb) {
        Some(true) => report(
            a,
            b,
            ComparisonMethod::MutuallyExclusiveTemporalBounds,
            ConflictClassification::Contradiction,
            ComparisonOutcome::Contradiction,
            "mutually exclusive bounded event times",
            None,
        ),
        Some(false) => report(
            a,
            b,
            ComparisonMethod::MutuallyExclusiveTemporalBounds,
            ConflictClassification::Compatible,
            ComparisonOutcome::Compatible,
            "temporal bounds overlap or match",
            None,
        ),
        None => report(
            a,
            b,
            ComparisonMethod::MutuallyExclusiveTemporalBounds,
            ConflictClassification::NotComparable,
            ComparisonOutcome::NotComparable,
            "temporal qualifiers are not comparable as bounded intervals",
            Some("relational/approximate/unknown times are preserved unresolved".into()),
        ),
    }
}

fn report(
    a: &Claim,
    b: &Claim,
    method: ComparisonMethod,
    classification: ConflictClassification,
    outcome: ComparisonOutcome,
    explanation: &str,
    unresolved_limitations: Option<String>,
) -> ConflictReport {
    let (claim_a, claim_b, explanation) = if a.claim_id <= b.claim_id {
        (
            a.claim_id.clone(),
            b.claim_id.clone(),
            explanation.to_string(),
        )
    } else {
        (
            b.claim_id.clone(),
            a.claim_id.clone(),
            explanation.to_string(),
        )
    };
    ConflictReport {
        claim_a,
        claim_b,
        method,
        classification,
        outcome,
        context: a.context.clone(),
        explanation,
        unresolved_limitations,
    }
}

/// Pairwise conflict scan; deterministic claim-id ordering; only emits contradictions
/// plus optional not_comparable records when `include_non_conflicts` is true.
pub fn detect_conflicts(claims: &[Claim], include_non_conflicts: bool) -> Vec<ConflictReport> {
    let mut sorted: Vec<&Claim> = claims.iter().collect();
    sorted.sort_by(|a, b| a.claim_id.cmp(&b.claim_id));
    let mut out = Vec::new();
    for i in 0..sorted.len() {
        for j in (i + 1)..sorted.len() {
            let r = compare_claims(sorted[i], sorted[j]);
            if r.outcome == ComparisonOutcome::Contradiction
                || (include_non_conflicts && r.outcome != ComparisonOutcome::Compatible)
            {
                out.push(r);
            }
        }
    }
    out.sort_by(|a, b| (&a.claim_a, &a.claim_b).cmp(&(&b.claim_a, &b.claim_b)));
    out
}
