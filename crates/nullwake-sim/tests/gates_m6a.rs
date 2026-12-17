//! M6A acceptance gates — Evidence Provenance and Epistemic Boundaries.
//! Experiments 001–020 plus acceptance checks A–X (as applicable in-test).

use std::collections::BTreeMap;
use std::time::Instant;

use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::evidence::catalog::EvidenceCatalogManifest;
use nullwake_sim::evidence::claim::{
    Claim, ClaimProvenance, ClaimStatus, ClaimType, ClaimValue, CLAIM_SCHEMA_VERSION,
};
use nullwake_sim::evidence::conflict::{compare_claims, ComparisonOutcome, ConflictClassification};
use nullwake_sim::evidence::epistemic::EpistemicClass;
use nullwake_sim::evidence::fixture::case_syn_001;
use nullwake_sim::evidence::independence::IndependenceKind;
use nullwake_sim::evidence::provenance::{EntityRef, ProvenanceEdge, ProvenanceRelation};
use nullwake_sim::evidence::record::{
    EvidenceContent, EvidenceRecord, EvidenceRecordType, SourceRef, EVIDENCE_SCHEMA_VERSION,
};
use nullwake_sim::evidence::source::{
    AccessibilityStatus, SourceCategory, SourceRecord, SOURCE_SCHEMA_VERSION,
};
use nullwake_sim::evidence::space::{CoordinateRef, LocationQualifier};
use nullwake_sim::evidence::time::{
    CalendarDate, TemporalQualifier, TimeInstant, TimeReferenceFrame,
};
use nullwake_sim::evidence::unknown::{FieldPresence, PresenceKind};
use nullwake_sim::evidence::{EvidenceCatalog, CATALOG_SCHEMA_VERSION};

fn mini_source(id: &str, cat: SourceCategory) -> SourceRecord {
    SourceRecord {
        schema_version: SOURCE_SCHEMA_VERSION.into(),
        source_id: id.into(),
        category: cat,
        title: format!("title-{id}"),
        originator: None,
        creation: FieldPresence::Unknown { notes: None },
        acquisition_date: FieldPresence::Unknown { notes: None },
        original_reference: None,
        document_locator: None,
        source_language: Some("en".into()),
        content_digest: None,
        parent_sources: vec![],
        provenance_notes: None,
        accessibility: AccessibilityStatus::SyntheticOnly,
        record_digest: None,
    }
    .with_digest()
    .unwrap()
}

fn text_evidence(id: &str, source: &str, epistemic: EpistemicClass) -> EvidenceRecord {
    EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: id.into(),
        source: SourceRef::Source(source.into()),
        record_type: EvidenceRecordType::Report,
        epistemic_class: epistemic,
        content: EvidenceContent::Text {
            body: format!("body-{id}"),
        },
        original_wording: None,
        event_time: FieldPresence::Unknown { notes: None },
        observation_time: FieldPresence::Unknown { notes: None },
        recording_time: FieldPresence::Unknown { notes: None },
        location: FieldPresence::Unknown { notes: None },
        collection_method: None,
        uncertainty_notes: None,
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    }
    .with_digest()
    .unwrap()
}

#[test]
fn gate_a_baseline_m5e_committed() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../configs/examples/m5e_exp001_integrated_baseline.toml");
    let cfg = ExperimentConfig::load_toml(&root).expect("M5E baseline config");
    assert_eq!(cfg.schema_version, "1.0.0");
}

#[test]
fn exp001_source_registration() {
    let mut cat = EvidenceCatalog::new("exp001");
    let s = mini_source("S1", SourceCategory::WitnessAccount);
    let dig = s.record_digest.clone().unwrap();
    cat.insert_source(s).unwrap();
    assert_eq!(
        cat.sources["S1"].record_digest.as_deref(),
        Some(dig.as_str())
    );
    let report = cat.validate().unwrap();
    assert!(report.ok, "{:?}", report.issues);
}

#[test]
fn exp002_evidence_registration() {
    let mut cat = EvidenceCatalog::new("exp002");
    cat.insert_source(mini_source("S1", SourceCategory::MeasurementRecord))
        .unwrap();
    cat.insert_evidence(text_evidence("E1", "S1", EpistemicClass::Measurement))
        .unwrap();
    cat.insert_evidence({
        let mut e = text_evidence("E2", "S1", EpistemicClass::ReportedSecondhand);
        e.record_type = EvidenceRecordType::Report;
        e.with_digest().unwrap()
    })
    .unwrap();
    cat.insert_evidence({
        let mut e = text_evidence("E3", "S1", EpistemicClass::Interpretation);
        e.record_type = EvidenceRecordType::Interpretation;
        e.with_digest().unwrap()
    })
    .unwrap();
    assert_eq!(cat.evidence.len(), 3);
}

#[test]
fn exp003_provenance_chain() {
    let cat = case_syn_001().unwrap();
    let trace = cat.trace_provenance(&EntityRef::claim("CL-FAIL-WINDOW"));
    assert!(
        trace
            .iter()
            .any(|(_, e)| *e == EntityRef::evidence("EV-CALC-01")),
        "interpretation should reach calculation"
    );
    // Walk further: calc derives from meas + maint
    let calc_trace = cat.trace_provenance(&EntityRef::evidence("EV-CALC-01"));
    let ids: Vec<_> = calc_trace
        .iter()
        .map(|(_, e)| e.id_str().to_string())
        .collect();
    assert!(ids.contains(&"EV-MEAS-01".to_string()));
    assert!(ids.contains(&"EV-MAINT-01".to_string()));
}

#[test]
fn exp004_conflicting_testimony() {
    let cat = case_syn_001().unwrap();
    let conflicts = cat.report_conflicts();
    assert!(
        conflicts.iter().any(|c| {
            c.claim_a == "CL-POWER-A"
                && c.claim_b == "CL-POWER-B"
                && c.outcome == ComparisonOutcome::Contradiction
        }),
        "expected power conflict: {conflicts:?}"
    );
}

#[test]
fn exp005_dependent_corroboration() {
    let cat = case_syn_001().unwrap();
    let ind = cat
        .assess_pair_independence("EV-WIT-A", "EV-QUOTE-01")
        .unwrap();
    assert_eq!(
        ind.kind,
        IndependenceKind::Dependent,
        "quote of witness is not independent: {ind:?}"
    );
    let ind2 = cat
        .assess_pair_independence("EV-MAINT-01", "EV-SUMMARY-01")
        .unwrap();
    assert_eq!(ind2.kind, IndependenceKind::Dependent);
}

#[test]
fn exp006_temporal_uncertainty() {
    // Exact
    TemporalQualifier::Exact {
        instant: TimeInstant::unix_utc(100),
    }
    .validate()
    .unwrap();
    // Bounded
    TemporalQualifier::BoundedInterval {
        start: TimeInstant::unix_utc(100),
        end_inclusive: TimeInstant::unix_utc(200),
    }
    .validate()
    .unwrap();
    // Malformed interval
    assert!(TemporalQualifier::BoundedInterval {
        start: TimeInstant::unix_utc(200),
        end_inclusive: TimeInstant::unix_utc(100),
    }
    .validate()
    .is_err());
    // Approximate / relational / unknown preserved
    let approx = TemporalQualifier::Approximate {
        description: "after sunset".into(),
        anchor: None,
    };
    approx.validate().unwrap();
    let rel = TemporalQualifier::AfterEvent {
        event_id: "sunset".into(),
        notes: None,
    };
    rel.validate().unwrap();
    assert!(matches!(
        TemporalQualifier::Unknown { notes: None },
        TemporalQualifier::Unknown { .. }
    ));
    // Relational not comparable as bounds
    assert!(approx.mutually_exclusive_bounds(&rel).is_none());
}

#[test]
fn exp006b_exact_calendar_date_not_midnight_instant() {
    let date = CalendarDate::new(1959, 2, 28).unwrap();
    assert_eq!(date.to_iso8601(), "1959-02-28");
    assert!(date.as_time_instant().is_none(), "must not invent midnight");

    let cal = TemporalQualifier::ExactCalendarDate { date: date.clone() };
    cal.validate().unwrap();
    assert!(!cal.is_instant_precision());
    assert!(cal.as_exact_instant().is_none());

    // Instant-precision exact event timestamps retain instant semantics.
    let event = TemporalQualifier::Exact {
        instant: TimeInstant::unix_utc(1_000_000),
    };
    assert!(event.is_instant_precision());
    assert_eq!(event.as_exact_instant().unwrap().epoch_seconds, 1_000_000);
    assert_eq!(
        event.as_exact_instant().unwrap().as_unix_utc_seconds(),
        Some(1_000_000)
    );

    // Calendar date cannot silently participate in instant arithmetic/comparisons.
    assert!(cal.comparable_overlap(&event).is_none());
    assert!(event.comparable_overlap(&cal).is_none());
    assert!(cal.mutually_exclusive_bounds(&event).is_none());

    // Two calendar dates are equal by Y-M-D identity, not via epoch conversion.
    let same = TemporalQualifier::ExactCalendarDate {
        date: CalendarDate::new(1959, 2, 28).unwrap(),
    };
    assert_eq!(cal, same);
    assert!(cal.comparable_overlap(&same).is_none());

    // DocumentaryUnspecified instant never silently becomes Unix UTC.
    let doc = TimeInstant {
        epoch_seconds: -342_144_000,
        reference_frame: TimeReferenceFrame::DocumentaryUnspecified,
    };
    assert!(doc.as_unix_utc_seconds().is_none());
    let doc_exact = TemporalQualifier::Exact {
        instant: doc.clone(),
    };
    let utc_exact = TemporalQualifier::Exact {
        instant: TimeInstant::unix_utc(-342_144_000),
    };
    assert!(
        doc_exact.comparable_overlap(&utc_exact).is_none(),
        "DocumentaryUnspecified must not compare as UTC"
    );

    // Approximate historical dates remain approximate.
    let approx = TemporalQualifier::Approximate {
        description: "late February 1959".into(),
        anchor: None,
    };
    approx.validate().unwrap();
    assert!(!matches!(
        approx,
        TemporalQualifier::ExactCalendarDate { .. }
    ));
    assert!(approx.comparable_overlap(&cal).is_none());

    // Invalid calendar dates rejected.
    assert!(CalendarDate::new(1959, 2, 29).is_err());
    assert!(CalendarDate::new(1959, 13, 1).is_err());
    assert!(CalendarDate::new(1959, 0, 1).is_err());
    assert!(CalendarDate::new(1959, 4, 31).is_err());
    assert!(TemporalQualifier::ExactCalendarDate {
        date: CalendarDate {
            year: 1959,
            month: 2,
            day: 30,
        }
    }
    .validate()
    .is_err());
    // Leap day accepted in leap year.
    CalendarDate::new(1960, 2, 29).unwrap();
}

#[test]
fn exp007_spatial_uncertainty() {
    LocationQualifier::Exact {
        x: 1.0,
        y: 2.0,
        z: None,
        crs: CoordinateRef::Wgs84Degrees,
        units: "deg".into(),
    }
    .validate()
    .unwrap();
    LocationQualifier::BoundedRegion {
        min_x: 0.0,
        max_x: 1.0,
        min_y: 0.0,
        max_y: 1.0,
        min_z: None,
        max_z: None,
        crs: CoordinateRef::NullwakeLocalMetres,
        units: "m".into(),
    }
    .validate()
    .unwrap();
    LocationQualifier::Approximate {
        description: "near the shed".into(),
        nominal: None,
    }
    .validate()
    .unwrap();
    LocationQualifier::Unknown { notes: None }
        .validate()
        .unwrap();
    // No silent CRS transform asserted — WGS84 stays WGS84
    let cat = case_syn_001().unwrap();
    let photo = &cat.evidence["EV-PHOTO-01"];
    assert!(matches!(
        photo.location.as_known(),
        Some(LocationQualifier::BoundedRegion { .. })
    ));
}

#[test]
fn exp008_missing_versus_negative() {
    let cat = case_syn_001().unwrap();
    let gap = &cat.evidence["EV-GAP-INSP"];
    assert_eq!(gap.record_type, EvidenceRecordType::DocumentaryGap);
    match &gap.content {
        EvidenceContent::Empty {
            reason: FieldPresence::NotRecorded { .. },
        } => {}
        other => panic!("gap should be NotRecorded, got {other:?}"),
    }
    let neg = &cat.evidence["EV-SEARCH-NEG"];
    assert_eq!(neg.record_type, EvidenceRecordType::NegativeFinding);
    match &neg.content {
        EvidenceContent::Empty {
            reason:
                FieldPresence::NegativeObservation {
                    observational_context,
                    ..
                },
        } => {
            assert!(observational_context.contains("perimeter"));
        }
        other => panic!("expected NegativeObservation, got {other:?}"),
    }
    assert_ne!(
        gap.content.presence_discriminant(),
        neg.content.presence_discriminant()
    );
}

trait PresenceDisc {
    fn presence_discriminant(&self) -> &'static str;
}
impl PresenceDisc for EvidenceContent {
    fn presence_discriminant(&self) -> &'static str {
        match self {
            EvidenceContent::Empty { reason } => match reason.presence_kind() {
                PresenceKind::NotRecorded => "not_recorded",
                PresenceKind::NegativeObservation => "negative",
                _ => "other",
            },
            _ => "non_empty",
        }
    }
}

#[test]
fn exp009_measurement_compatibility() {
    let cat = case_syn_001().unwrap();
    let a = cat.get_claim("CL-V-A").unwrap();
    let b = cat.get_claim("CL-V-B").unwrap();
    let r = compare_claims(a, b);
    assert_eq!(
        r.outcome,
        ComparisonOutcome::Compatible,
        "overlapping uncertainty should not contradict: {r:?}"
    );

    let t1 = cat.get_claim("CL-V-T1").unwrap();
    let t2 = cat.get_claim("CL-V-T2").unwrap();
    let r2 = compare_claims(t1, t2);
    assert_eq!(
        r2.outcome,
        ComparisonOutcome::Compatible,
        "time-separated measurements: {r2:?}"
    );

    // Genuinely non-overlapping same context/time
    let mut x = a.clone();
    x.claim_id = "CL-V-FAR".into();
    x.value = ClaimValue::Number {
        value: 100.0,
        units: "V".into(),
        uncertainty_absolute: Some(0.1),
    };
    let r3 = compare_claims(a, &x);
    assert_eq!(r3.classification, ConflictClassification::Contradiction);
}

#[test]
fn exp010_revision_preservation() {
    let cat = case_syn_001().unwrap();
    let orig = &cat.evidence["EV-MEAS-01-ORIG"];
    let corr = &cat.evidence["EV-MEAS-01-CORR"];
    assert!(cat.evidence.contains_key("EV-MEAS-01-ORIG"));
    assert_eq!(corr.corrects.as_deref(), Some("EV-MEAS-01-ORIG"));
    assert!(orig.digest.is_some());
    assert_ne!(orig.digest, corr.digest);
    // Correction edge present
    assert!(cat.edges.iter().any(|e| {
        e.relation == ProvenanceRelation::Corrects
            && e.from == EntityRef::evidence("EV-MEAS-01-CORR")
            && e.to == EntityRef::evidence("EV-MEAS-01-ORIG")
    }));
}

#[test]
fn exp011_hypothesis_isolation() {
    let cat = case_syn_001().unwrap();
    let hyp = &cat.evidence["EV-HYP-01"];
    assert_eq!(hyp.epistemic_class, EpistemicClass::HypotheticalAssumption);
    assert_eq!(hyp.record_type, EvidenceRecordType::Hypothesis);
    let claim = cat.get_claim("CL-HYP-ICE").unwrap();
    assert_eq!(
        claim.provenance.epistemic_class,
        EpistemicClass::HypotheticalAssumption
    );
    assert_eq!(claim.status, ClaimStatus::Unresolved);
    assert!(EpistemicClass::is_forbidden_silent_reclassification(
        EpistemicClass::HypotheticalAssumption,
        EpistemicClass::DirectRecordedObservation
    ));
}

#[test]
fn exp012_derived_calculation_provenance() {
    let cat = case_syn_001().unwrap();
    let calc = &cat.evidence["EV-CALC-01"];
    assert_eq!(calc.epistemic_class, EpistemicClass::DerivedCalculation);
    match &calc.content {
        EvidenceContent::Structured { fields } => {
            let map: BTreeMap<_, _> = fields.iter().cloned().collect();
            assert_eq!(
                map.get("method").map(|s| s.as_str()),
                Some("voltage_drop_window_v1")
            );
            assert!(map.get("inputs").unwrap().contains("EV-MEAS-01"));
        }
        other => panic!("expected structured calc, {other:?}"),
    }
    let trace = cat.trace_provenance(&EntityRef::evidence("EV-CALC-01"));
    assert!(trace.len() >= 2);
}

#[test]
fn exp013_invalid_references() {
    let mut cat = EvidenceCatalog::new("exp013");
    cat.insert_source(mini_source("S1", SourceCategory::SyntheticFixture))
        .unwrap();
    // Dangling source
    let bad = text_evidence("E1", "MISSING", EpistemicClass::Unknown);
    assert!(cat.insert_evidence(bad).is_err());

    cat.insert_evidence(text_evidence("E1", "S1", EpistemicClass::Unknown))
        .unwrap();
    // Dangling edge
    let edge = ProvenanceEdge::new(
        EntityRef::evidence("E1"),
        EntityRef::evidence("NOPE"),
        ProvenanceRelation::DerivedFrom,
    );
    assert!(cat.insert_edge(edge).is_err());

    // Cycle
    cat.insert_evidence(text_evidence("E2", "S1", EpistemicClass::Unknown))
        .unwrap();
    cat.insert_edge(ProvenanceEdge::new(
        EntityRef::evidence("E1"),
        EntityRef::evidence("E2"),
        ProvenanceRelation::DerivedFrom,
    ))
    .unwrap();
    assert!(cat
        .insert_edge(ProvenanceEdge::new(
            EntityRef::evidence("E2"),
            EntityRef::evidence("E1"),
            ProvenanceRelation::DerivedFrom,
        ))
        .is_err());
}

#[test]
fn exp014_deterministic_catalog_serialization() {
    let a = case_syn_001().unwrap();
    // Rebuild (insertion order in fixture is fixed, but re-digest)
    let b = case_syn_001().unwrap();
    assert_eq!(a.compute_digest().unwrap(), b.compute_digest().unwrap());

    // Different edge insertion order then canonicalize
    let mut c1 = EvidenceCatalog::new("ord");
    c1.insert_source(mini_source("S1", SourceCategory::SyntheticFixture))
        .unwrap();
    c1.insert_evidence(text_evidence("E1", "S1", EpistemicClass::Unknown))
        .unwrap();
    c1.insert_evidence(text_evidence("E2", "S1", EpistemicClass::Unknown))
        .unwrap();
    c1.insert_edge(ProvenanceEdge::new(
        EntityRef::evidence("E1"),
        EntityRef::evidence("E2"),
        ProvenanceRelation::DependsOn,
    ))
    .unwrap();

    let mut c2 = EvidenceCatalog::new("ord");
    c2.insert_source(mini_source("S1", SourceCategory::SyntheticFixture))
        .unwrap();
    c2.insert_evidence(text_evidence("E2", "S1", EpistemicClass::Unknown))
        .unwrap();
    c2.insert_evidence(text_evidence("E1", "S1", EpistemicClass::Unknown))
        .unwrap();
    c2.insert_edge(ProvenanceEdge::new(
        EntityRef::evidence("E1"),
        EntityRef::evidence("E2"),
        ProvenanceRelation::DependsOn,
    ))
    .unwrap();

    assert_eq!(c1.compute_digest().unwrap(), c2.compute_digest().unwrap());
    assert_eq!(CATALOG_SCHEMA_VERSION, "1.0.0");
}

#[test]
fn exp015_integrity_and_tamper() {
    let cat = case_syn_001().unwrap();
    let trusted = EvidenceCatalogManifest::from_catalog(&cat).unwrap();
    cat.verify_manifest(&trusted).unwrap();

    let mut tampered = cat.clone();
    tampered.evidence.get_mut("EV-WIT-A").unwrap().content = EvidenceContent::Text {
        body: "TAMPERED".into(),
    };
    // Clear digests so validation doesn't trip on record digest first
    tampered.evidence.get_mut("EV-WIT-A").unwrap().digest = None;
    tampered.catalog_digest = None;
    assert!(tampered.verify_manifest(&trusted).is_err());

    // Authenticity limitation explicit
    assert!(trusted
        .integrity_note
        .contains("do not establish authenticity"));
    assert!(trusted.trust_root.is_none());
}

#[test]
fn exp016_source_independence_uncertainty() {
    let mut cat = EvidenceCatalog::new("exp016");
    cat.insert_source(mini_source("S1", SourceCategory::SecondarySummary))
        .unwrap();
    cat.insert_source(mini_source("S2", SourceCategory::SecondarySummary))
        .unwrap();
    cat.insert_evidence(text_evidence(
        "E1",
        "S1",
        EpistemicClass::ReportedSecondhand,
    ))
    .unwrap();
    cat.insert_evidence(text_evidence(
        "E2",
        "S2",
        EpistemicClass::ReportedSecondhand,
    ))
    .unwrap();
    // Distinct IDs + derivative categories + no lineage → unknown, not independent
    let ind = cat.assess_pair_independence("E1", "E2").unwrap();
    assert_eq!(ind.kind, IndependenceKind::Unknown, "{ind:?}");
}

#[test]
fn exp017_simulation_isolation() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../configs/examples/m5e_exp001_integrated_baseline.toml");
    let cfg = ExperimentConfig::load_toml(&root).unwrap();
    let before = SimulationEngine::run(&cfg).unwrap();
    let hash_before = before.final_state_hash.clone();

    // Mutate evidence catalog (in-memory) — must not touch sim
    let mut cat = case_syn_001().unwrap();
    cat.insert_source(mini_source("S-EXTRA", SourceCategory::SyntheticFixture))
        .unwrap();
    let _ = cat.compute_digest().unwrap();

    let after = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(after.final_state_hash, hash_before);
    assert_eq!(after.agents.len(), before.agents.len());
}

#[test]
fn exp018_unknown_field_handling() {
    assert_ne!(PresenceKind::Known, PresenceKind::NotRecorded);
    assert_ne!(PresenceKind::NotRecorded, PresenceKind::NegativeObservation);
    assert_ne!(PresenceKind::ExplicitlyAbsent, PresenceKind::Unknown);
    assert_ne!(PresenceKind::SourceUnavailable, PresenceKind::NotApplicable);

    let known = FieldPresence::<i32>::Known(1);
    let approx = FieldPresence::Approximate {
        value: 1,
        notes: None,
    };
    let missing = FieldPresence::<i32>::NotRecorded { notes: None };
    let neg = FieldPresence::<i32>::NegativeObservation {
        observational_context: "searched X".into(),
        notes: None,
    };
    assert!(known.is_known_or_approximate());
    assert!(approx.is_known_or_approximate());
    assert!(missing.is_documentary_gap());
    assert!(!neg.is_documentary_gap());
    assert_eq!(neg.presence_kind(), PresenceKind::NegativeObservation);
}

#[test]
fn exp019_catalog_operations() {
    let cat = case_syn_001().unwrap();
    assert!(cat.validate().unwrap().ok);
    assert!(!cat.list_sources().is_empty());
    assert!(!cat.list_evidence().is_empty());
    assert!(cat.get_claim("CL-POWER-A").is_some());
    let found = cat.find_claims(Some("station_power_overnight"), None);
    assert_eq!(found.len(), 2);
    assert!(!cat.report_conflicts().is_empty());
    let unknowns = cat.report_unknown_fields();
    assert!(unknowns.iter().any(|(_, _, k)| *k != PresenceKind::Known));
    let dig = cat.compute_digest().unwrap();
    assert_eq!(dig.len(), 64);
}

#[test]
fn exp020_complete_synthetic_case() {
    let cat = case_syn_001().unwrap();
    let report = cat.evidence_report().unwrap();
    assert!(report.contains("CASE-SYN-001"));
    assert!(report.contains("Conflicts"));
    assert!(report.contains("CL-POWER-A"));
    assert!(report.contains("do not establish authenticity") || report.contains("Integrity"));
    let dig1 = cat.compute_digest().unwrap();
    let dig2 = case_syn_001().unwrap().compute_digest().unwrap();
    assert_eq!(dig1, dig2);

    // Required demonstrated distinctions
    assert_eq!(
        cat.evidence["EV-WIT-A"].epistemic_class,
        EpistemicClass::ReportedSecondhand
    );
    assert_eq!(
        cat.assess_pair_independence("EV-WIT-A", "EV-QUOTE-01")
            .unwrap()
            .kind,
        IndependenceKind::Dependent
    );
    assert!(!cat.report_conflicts().is_empty());
    assert_eq!(
        cat.evidence["EV-GAP-INSP"].record_type,
        EvidenceRecordType::DocumentaryGap
    );
    assert!(matches!(
        cat.evidence["EV-WIT-A"].event_time.presence_kind(),
        PresenceKind::Approximate
    ));
    assert_eq!(
        cat.evidence["EV-CALC-01"].epistemic_class,
        EpistemicClass::DerivedCalculation
    );
    assert!(cat.evidence.contains_key("EV-MEAS-01-ORIG"));
    assert_eq!(
        cat.evidence["EV-HYP-01"].epistemic_class,
        EpistemicClass::HypotheticalAssumption
    );
    assert_eq!(
        cat.get_claim("CL-HYP-ICE").unwrap().status,
        ClaimStatus::Unresolved
    );
}

#[test]
fn gate_no_confidence_probabilities() {
    let cat = case_syn_001().unwrap();
    let json = cat.to_json_pretty().unwrap();
    assert!(!json.contains("confidence_score"));
    assert!(!json.contains("posterior"));
    assert!(!json.contains("p_value"));
}

#[test]
fn gate_no_silent_epistemic_promotion() {
    assert!(EpistemicClass::is_forbidden_silent_reclassification(
        EpistemicClass::ReportedSecondhand,
        EpistemicClass::DirectRecordedObservation
    ));
    // Demotion / lateral away from observation is not a silent promotion
    assert!(!EpistemicClass::requires_reviewed_transition(
        EpistemicClass::DirectRecordedObservation,
        EpistemicClass::ReportedSecondhand
    ));
    // Measurement is NOT ranked above witness reports — neither transition is a "rank climb"
    assert!(!EpistemicClass::requires_reviewed_transition(
        EpistemicClass::Measurement,
        EpistemicClass::ReportedSecondhand
    ));
    assert!(EpistemicClass::requires_reviewed_transition(
        EpistemicClass::ReportedSecondhand,
        EpistemicClass::Measurement
    ));
    // Derived is not "stronger" than a report as a universal hierarchy; only specific
    // promotions into observation/measurement are denied.
    assert!(!EpistemicClass::requires_reviewed_transition(
        EpistemicClass::ReportedSecondhand,
        EpistemicClass::DerivedCalculation
    ));
    assert!(EpistemicClass::validate_transition(
        EpistemicClass::HypotheticalAssumption,
        EpistemicClass::DirectRecordedObservation,
        None
    )
    .is_err());
    assert!(EpistemicClass::validate_transition(
        EpistemicClass::HypotheticalAssumption,
        EpistemicClass::DirectRecordedObservation,
        Some("reviewed: instrument confirmed hypothesis framing was wrong")
    )
    .is_ok());
}

#[test]
fn audit_epistemic_not_credibility_scores() {
    // Categories are labels — no numeric rank API remains.
    // Measurement vs witness: neither is universally "more true".
    assert!(!EpistemicClass::requires_reviewed_transition(
        EpistemicClass::Measurement,
        EpistemicClass::ReportedSecondhand
    ));
    // Claim status is evidentiary, not objective truth
    assert_ne!(format!("{:?}", ClaimStatus::Supported), "true");
}

#[test]
fn audit_freeform_notes_ignored_in_conflict() {
    let cat = case_syn_001().unwrap();
    let a = cat.get_claim("CL-V-A").unwrap();
    let b = cat.get_claim("CL-V-B").unwrap();
    assert_ne!(a.freeform_notes, b.freeform_notes);
    assert_eq!(a.measurement_conditions, b.measurement_conditions);
    let r = compare_claims(a, b);
    assert_eq!(
        r.outcome,
        ComparisonOutcome::Compatible,
        "differing freeform_notes must not drive conflict: {r:?}"
    );
}

#[test]
fn audit_tamper_source_claim_edge_revision() {
    let cat = case_syn_001().unwrap();
    let trusted = EvidenceCatalogManifest::from_catalog(&cat).unwrap();

    let mut t = cat.clone();
    t.sources.get_mut("SRC-WIT-A").unwrap().title = "TAMPERED SOURCE".into();
    t.sources.get_mut("SRC-WIT-A").unwrap().record_digest = None;
    t.catalog_digest = None;
    assert!(t.verify_manifest(&trusted).is_err());

    let mut t = cat.clone();
    t.claims.get_mut("CL-POWER-A").unwrap().value = ClaimValue::Categorical {
        value: "powered".into(),
        exclusive: true,
    };
    t.claims.get_mut("CL-POWER-A").unwrap().digest = None;
    t.catalog_digest = None;
    assert!(t.verify_manifest(&trusted).is_err());

    let mut t = cat.clone();
    t.edges.push(ProvenanceEdge::new(
        EntityRef::evidence("EV-WIT-A"),
        EntityRef::evidence("EV-WIT-B"),
        ProvenanceRelation::DependsOn,
    ));
    t.catalog_digest = None;
    assert!(t.verify_manifest(&trusted).is_err());

    let mut t = cat.clone();
    t.evidence.get_mut("EV-MEAS-01-CORR").unwrap().corrects = Some("EV-WIT-A".into());
    t.evidence.get_mut("EV-MEAS-01-CORR").unwrap().digest = None;
    t.catalog_digest = None;
    assert!(t.verify_manifest(&trusted).is_err());

    assert!(trusted.trust_root.is_none());
    assert!(trusted
        .integrity_note
        .contains("do not establish authenticity"));
}

#[test]
fn audit_support_edges_not_derivation_cycles() {
    let cat = case_syn_001().unwrap();
    // Supports/Disputes must not create derivation cycles
    assert!(cat.validate().unwrap().ok);
    // Mutual support would be non-derivation; derivation cycle still rejected
    let mut c = EvidenceCatalog::new("cycle-support");
    c.insert_source(mini_source("S1", SourceCategory::SyntheticFixture))
        .unwrap();
    c.insert_evidence(text_evidence("E1", "S1", EpistemicClass::Unknown))
        .unwrap();
    c.insert_evidence(text_evidence("E2", "S1", EpistemicClass::Unknown))
        .unwrap();
    c.insert_edge(ProvenanceEdge::new(
        EntityRef::evidence("E1"),
        EntityRef::evidence("E2"),
        ProvenanceRelation::Supports,
    ))
    .unwrap();
    c.insert_edge(ProvenanceEdge::new(
        EntityRef::evidence("E2"),
        EntityRef::evidence("E1"),
        ProvenanceRelation::Disputes,
    ))
    .unwrap();
    assert!(c.validate().unwrap().ok);
}

#[test]
fn bench_catalog_scaling() {
    let scales = [10usize, 100, 1000];
    let mut rows = Vec::new();
    for n in scales {
        let mut cat = EvidenceCatalog::new(format!("bench-{n}"));
        for i in 0..n {
            let sid = format!("S{i:05}");
            cat.insert_source(mini_source(&sid, SourceCategory::SyntheticFixture))
                .unwrap();
            cat.insert_evidence(text_evidence(
                &format!("E{i:05}"),
                &sid,
                EpistemicClass::Unknown,
            ))
            .unwrap();
            if i > 0 {
                let _ = cat.insert_edge(ProvenanceEdge::new(
                    EntityRef::evidence(format!("E{i:05}")),
                    EntityRef::evidence(format!("E{:05}", i - 1)),
                    ProvenanceRelation::DependsOn,
                ));
            }
            if i % 3 == 0 {
                let mut claim = Claim {
                    schema_version: CLAIM_SCHEMA_VERSION.into(),
                    claim_id: format!("C{i:05}"),
                    subject: format!("subj-{}", i % 7),
                    claim_type: ClaimType::Categorical,
                    value: ClaimValue::Categorical {
                        value: format!("v{}", i % 2),
                        exclusive: true,
                    },
                    context: Some("bench".into()),
                    time_qualifier: FieldPresence::Unknown { notes: None },
                    location_qualifier: FieldPresence::Unknown { notes: None },
                    units: None,
                    supporting_evidence: vec![format!("E{i:05}")],
                    disputing_evidence: vec![],
                    provenance: ClaimProvenance {
                        epistemic_class: EpistemicClass::ReportedSecondhand,
                        method: None,
                        notes: None,
                    },
                    status: ClaimStatus::Reported,
                    measurement_conditions: None,
                    freeform_notes: None,
                    supersedes: None,
                    digest: None,
                };
                claim = claim.with_digest().unwrap();
                cat.insert_claim(claim).unwrap();
            }
        }

        let t0 = Instant::now();
        let _ = cat.validate().unwrap();
        let validate_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = Instant::now();
        let dig = cat.compute_digest().unwrap();
        let digest_ms = t1.elapsed().as_secs_f64() * 1000.0;

        let t2 = Instant::now();
        let _ = cat.trace_provenance(&EntityRef::evidence(format!("E{:05}", n - 1)));
        let trace_ms = t2.elapsed().as_secs_f64() * 1000.0;

        let t3 = Instant::now();
        let _ = cat.report_conflicts();
        let conflict_ms = t3.elapsed().as_secs_f64() * 1000.0;

        rows.push((n, validate_ms, digest_ms, trace_ms, conflict_ms, dig));
    }
    // 10k if practical — light check at 1000 already exercised
    eprintln!("m6a bench rows: {rows:?}");
    assert!(rows[0].1 < 5_000.0);
}
