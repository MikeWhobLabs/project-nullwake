//! CASE-SYN-001: Remote Research Station Incident (fully fictional).
//!
//! Demonstrates epistemic boundaries without historical Dyatlov material.

use crate::error::Result;

use super::catalog::EvidenceCatalog;
use super::claim::{
    Claim, ClaimProvenance, ClaimStatus, ClaimType, ClaimValue, CLAIM_SCHEMA_VERSION,
};
use super::epistemic::EpistemicClass;
use super::provenance::{EntityRef, ProvenanceEdge, ProvenanceRelation};
use super::record::{
    EvidenceContent, EvidenceRecord, EvidenceRecordType, SourceRef, EVIDENCE_SCHEMA_VERSION,
};
use super::source::{AccessibilityStatus, SourceCategory, SourceRecord, SOURCE_SCHEMA_VERSION};
use super::space::{CoordinateRef, LocationQualifier};
use super::time::{TemporalQualifier, TimeInstant};
use super::unknown::FieldPresence;

/// Build the complete synthetic case catalog.
pub fn case_syn_001() -> Result<EvidenceCatalog> {
    let mut cat = EvidenceCatalog::new("CASE-SYN-001");
    cat.title = Some("Remote Research Station Incident (synthetic)".into());

    // --- Sources ---
    cat.insert_source(source(
        "SRC-INSTR-01",
        SourceCategory::MeasurementRecord,
        "Station power-rail voltmeter log (channel A)",
        Some("Automated logger A-12"),
        AccessibilityStatus::SyntheticOnly,
        &[],
        Some("Synthetic instrument file; not a real station."),
    )?)?;

    cat.insert_source(source(
        "SRC-MAINT-01",
        SourceCategory::ContemporaneousDocument,
        "Overnight maintenance log — 14 Mar 2099",
        Some("Tech R. Vale"),
        AccessibilityStatus::SyntheticOnly,
        &[],
        Some("Synthetic contemporaneous log."),
    )?)?;

    cat.insert_source(source(
        "SRC-WIT-A",
        SourceCategory::WitnessAccount,
        "Witness A overnight statement",
        Some("Witness A (synthetic)"),
        AccessibilityStatus::SyntheticOnly,
        &[],
        None,
    )?)?;

    cat.insert_source(source(
        "SRC-WIT-B",
        SourceCategory::WitnessAccount,
        "Witness B overnight statement",
        Some("Witness B (synthetic)"),
        AccessibilityStatus::SyntheticOnly,
        &[],
        None,
    )?)?;

    cat.insert_source(source(
        "SRC-QUOTE-01",
        SourceCategory::SecondarySummary,
        "Regional bulletin quoting Witness A",
        Some("Northern Ridge Bulletin (synthetic)"),
        AccessibilityStatus::SyntheticOnly,
        &["SRC-WIT-A"],
        Some("Secondary summary; not independent of Witness A."),
    )?)?;

    cat.insert_source(source(
        "SRC-PHOTO-01",
        SourceCategory::Photograph,
        "Corridor photograph near breaker panel",
        Some("Unknown camera"),
        AccessibilityStatus::SyntheticOnly,
        &[],
        None,
    )?)?;

    cat.insert_source(source(
        "SRC-SUMMARY-01",
        SourceCategory::SecondarySummary,
        "Weekly ops digest repeating maintenance log excerpt",
        Some("Ops digest editor (synthetic)"),
        AccessibilityStatus::SyntheticOnly,
        &["SRC-MAINT-01"],
        Some("Repeats SRC-MAINT-01; not independent confirmation."),
    )?)?;

    cat.insert_source(source(
        "SRC-CALC-01",
        SourceCategory::DerivedAnalysis,
        "Calculated equipment-failure window",
        Some("Analyst desk (synthetic)"),
        AccessibilityStatus::SyntheticOnly,
        &["SRC-INSTR-01", "SRC-MAINT-01"],
        Some("Derived analysis; inputs required."),
    )?)?;

    cat.insert_source(source(
        "SRC-SEARCH-01",
        SourceCategory::PhysicalObservationRecord,
        "Perimeter search notes — morning of 15 Mar 2099",
        Some("Search lead K. Orth"),
        AccessibilityStatus::SyntheticOnly,
        &[],
        None,
    )?)?;

    cat.insert_source(source(
        "SRC-HYP-01",
        SourceCategory::DerivedAnalysis,
        "Hypothetical ice-load explanation memo",
        Some("Hypothesis author (synthetic)"),
        AccessibilityStatus::SyntheticOnly,
        &[],
        Some("Hypothesis document — not established evidence of cause."),
    )?)?;

    // Missing inspection: source unavailable
    cat.insert_source(source(
        "SRC-INSP-MISSING",
        SourceCategory::ContemporaneousDocument,
        "Scheduled 14 Mar evening panel inspection form",
        Some("Duty inspector (unassigned)"),
        AccessibilityStatus::Unavailable,
        &[],
        Some("Form was scheduled but no completed record is available."),
    )?)?;

    // --- Evidence records ---

    // Instrument reading with range
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-MEAS-01".into(),
        source: SourceRef::Source("SRC-INSTR-01".into()),
        record_type: EvidenceRecordType::Measurement,
        epistemic_class: EpistemicClass::Measurement,
        content: EvidenceContent::Measurement {
            quantity: "rail_voltage".into(),
            value: 48.2,
            units: "V".into(),
            uncertainty_absolute: Some(0.5),
            uncertainty_relative: None,
            conditions: Some("channel A, indoor enclosure, logger interval 60s".into()),
        },
        original_wording: Some("48.2 V ±0.5 (ch A)".into()),
        event_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_627_200), // fictional
        }),
        observation_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_627_200),
        }),
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_627_260),
        }),
        location: FieldPresence::Known(LocationQualifier::NamedUnresolved {
            name: "Station lab rack A".into(),
            notes: Some("Name only; no CRS coordinates".into()),
        }),
        collection_method: Some("Automated digital voltmeter log".into()),
        uncertainty_notes: Some("Manufacturer stated range ±0.5 V".into()),
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // Original measurement later corrected (revision preserves original)
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-MEAS-01-ORIG".into(),
        source: SourceRef::Source("SRC-INSTR-01".into()),
        record_type: EvidenceRecordType::Measurement,
        epistemic_class: EpistemicClass::Measurement,
        content: EvidenceContent::Measurement {
            quantity: "rail_voltage".into(),
            value: 52.0,
            units: "V".into(),
            uncertainty_absolute: Some(0.5),
            uncertainty_relative: None,
            conditions: Some("channel A — initial transcription".into()),
        },
        original_wording: Some("52.0 V (mis-transcribed)".into()),
        event_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_627_200),
        }),
        observation_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_627_200),
        }),
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_628_000),
        }),
        location: FieldPresence::NotRecorded { notes: None },
        collection_method: Some("Manual transcription from logger display".into()),
        uncertainty_notes: None,
        unknown_fields: vec!["location".into()],
        corrects: None,
        correction_reason: None,
        revision_id: Some("rev-0".into()),
        actor: Some("transcriber-synth".into()),
        revision_time: Some("2099-03-15T08:00:00Z".into()),
        digest: None,
    })?;

    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-MEAS-01-CORR".into(),
        source: SourceRef::Source("SRC-INSTR-01".into()),
        record_type: EvidenceRecordType::Correction,
        epistemic_class: EpistemicClass::Measurement,
        content: EvidenceContent::Measurement {
            quantity: "rail_voltage".into(),
            value: 48.2,
            units: "V".into(),
            uncertainty_absolute: Some(0.5),
            uncertainty_relative: None,
            conditions: Some("channel A — corrected from logger file".into()),
        },
        original_wording: Some("Corrected to 48.2 V from file hash match".into()),
        event_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_627_200),
        }),
        observation_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_627_200),
        }),
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_630_000),
        }),
        location: FieldPresence::NotRecorded { notes: None },
        collection_method: Some("File re-read after transcription error found".into()),
        uncertainty_notes: None,
        unknown_fields: vec![],
        corrects: Some("EV-MEAS-01-ORIG".into()),
        correction_reason: Some("Transcription error; original retained".into()),
        revision_id: Some("rev-1".into()),
        actor: Some("reviewer-synth".into()),
        revision_time: Some("2099-03-15T12:00:00Z".into()),
        digest: None,
    })?;

    // Maintenance log
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-MAINT-01".into(),
        source: SourceRef::Source("SRC-MAINT-01".into()),
        record_type: EvidenceRecordType::Report,
        epistemic_class: EpistemicClass::DirectRecordedObservation,
        content: EvidenceContent::Text {
            body: "Breaker panel checked at 22:10 station clock; no alarms visible.".into(),
        },
        original_wording: Some(
            "Breaker panel checked at 22:10 station clock; no alarms visible.".into(),
        ),
        event_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_618_200),
        }),
        observation_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_618_200),
        }),
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_618_500),
        }),
        location: FieldPresence::Known(LocationQualifier::Approximate {
            description: "Main corridor near breaker panel".into(),
            nominal: None,
        }),
        collection_method: Some("Handwritten contemporaneous log".into()),
        uncertainty_notes: Some("Station clock not synchronized to UTC in this fixture".into()),
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // Witness A — reports shutdown around "sometime after sunset"
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-WIT-A".into(),
        source: SourceRef::Source("SRC-WIT-A".into()),
        record_type: EvidenceRecordType::Report,
        epistemic_class: EpistemicClass::ReportedSecondhand,
        content: EvidenceContent::Text {
            body: "I heard the generators cut out sometime after sunset.".into(),
        },
        original_wording: Some("I heard the generators cut out sometime after sunset.".into()),
        event_time: FieldPresence::Approximate {
            value: TemporalQualifier::Approximate {
                description: "sometime after sunset".into(),
                anchor: None,
            },
            notes: Some("Must not be normalized to a precise clock timestamp".into()),
        },
        observation_time: FieldPresence::Approximate {
            value: TemporalQualifier::Approximate {
                description: "overnight, after sunset".into(),
                anchor: None,
            },
            notes: None,
        },
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_650_000),
        }),
        location: FieldPresence::Known(LocationQualifier::Approximate {
            description: "Bunk room, east wing".into(),
            nominal: None,
        }),
        collection_method: Some("Oral statement transcribed next morning".into()),
        uncertainty_notes: Some(
            "Report that Witness A made a statement — not established that generators cut out \
             exactly as described"
                .into(),
        ),
        unknown_fields: vec!["precise_event_time".into()],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // Witness B — conflicting account
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-WIT-B".into(),
        source: SourceRef::Source("SRC-WIT-B".into()),
        record_type: EvidenceRecordType::Report,
        epistemic_class: EpistemicClass::ReportedSecondhand,
        content: EvidenceContent::Text {
            body: "The lights stayed on all night; I read until 02:00.".into(),
        },
        original_wording: Some("The lights stayed on all night; I read until 02:00.".into()),
        event_time: FieldPresence::Known(TemporalQualifier::BoundedInterval {
            start: TimeInstant::unix_utc(4_078_620_000),
            end_inclusive: TimeInstant::unix_utc(4_078_640_000),
        }),
        observation_time: FieldPresence::Known(TemporalQualifier::BoundedInterval {
            start: TimeInstant::unix_utc(4_078_620_000),
            end_inclusive: TimeInstant::unix_utc(4_078_640_000),
        }),
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_651_000),
        }),
        location: FieldPresence::Known(LocationQualifier::Approximate {
            description: "Bunk room, west wing".into(),
            nominal: None,
        }),
        collection_method: Some("Oral statement transcribed next morning".into()),
        uncertainty_notes: None,
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // Later bulletin quoting Witness A
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-QUOTE-01".into(),
        source: SourceRef::Source("SRC-QUOTE-01".into()),
        record_type: EvidenceRecordType::Report,
        epistemic_class: EpistemicClass::ReportedSecondhand,
        content: EvidenceContent::Text {
            body: "Bulletin: Witness A said generators cut out after sunset.".into(),
        },
        original_wording: Some("According to Witness A, generators cut out after sunset.".into()),
        event_time: FieldPresence::NotRecorded {
            notes: Some("Bulletin does not independently establish event time".into()),
        },
        observation_time: FieldPresence::NotRecorded { notes: None },
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_700_000),
        }),
        location: FieldPresence::Unknown { notes: None },
        collection_method: Some("Secondary quotation".into()),
        uncertainty_notes: Some("Dependent on SRC-WIT-A / EV-WIT-A".into()),
        unknown_fields: vec!["event_time".into(), "location".into()],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    cat.insert_edge(
        ProvenanceEdge::new(
            EntityRef::evidence("EV-QUOTE-01"),
            EntityRef::evidence("EV-WIT-A"),
            ProvenanceRelation::Quotes,
        )
        .with_notes("Bulletin quotes Witness A"),
    )?;
    cat.insert_edge(ProvenanceEdge::new(
        EntityRef::source("SRC-QUOTE-01"),
        EntityRef::source("SRC-WIT-A"),
        ProvenanceRelation::DependsOn,
    ))?;

    // Photograph with uncertain timestamp
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-PHOTO-01".into(),
        source: SourceRef::Source("SRC-PHOTO-01".into()),
        record_type: EvidenceRecordType::Photograph,
        epistemic_class: EpistemicClass::DirectRecordedObservation,
        content: EvidenceContent::Text {
            body: "Photograph shows breaker panel with green indicator lamps.".into(),
        },
        original_wording: None,
        event_time: FieldPresence::Unknown {
            notes: Some("EXIF timestamp missing / camera clock unset".into()),
        },
        observation_time: FieldPresence::Unknown { notes: None },
        recording_time: FieldPresence::Approximate {
            value: TemporalQualifier::Approximate {
                description: "downloaded morning of 15 Mar 2099".into(),
                anchor: Some(TimeInstant::unix_utc(4_078_660_000)),
            },
            notes: Some("Download time is not event time".into()),
        },
        location: FieldPresence::Known(LocationQualifier::BoundedRegion {
            min_x: 10.0,
            max_x: 12.0,
            min_y: 4.0,
            max_y: 6.0,
            min_z: None,
            max_z: None,
            crs: CoordinateRef::NullwakeLocalMetres,
            units: "m".into(),
        }),
        collection_method: Some("Still photograph".into()),
        uncertainty_notes: Some(
            "Timestamp uncertain; location approximate to corridor segment".into(),
        ),
        unknown_fields: vec!["event_time".into()],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // Secondary summary of maintenance log
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-SUMMARY-01".into(),
        source: SourceRef::Source("SRC-SUMMARY-01".into()),
        record_type: EvidenceRecordType::Report,
        epistemic_class: EpistemicClass::ReportedSecondhand,
        content: EvidenceContent::Text {
            body: "Ops digest: maintenance log noted no alarms at 22:10.".into(),
        },
        original_wording: None,
        event_time: FieldPresence::NotRecorded { notes: None },
        observation_time: FieldPresence::NotRecorded { notes: None },
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_720_000),
        }),
        location: FieldPresence::NotRecorded { notes: None },
        collection_method: Some("Secondary summary".into()),
        uncertainty_notes: Some("Depends on EV-MAINT-01; not independent".into()),
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    cat.insert_edge(
        ProvenanceEdge::new(
            EntityRef::evidence("EV-SUMMARY-01"),
            EntityRef::evidence("EV-MAINT-01"),
            ProvenanceRelation::Summarizes,
        )
        .with_notes("Ops digest summarizes maintenance log"),
    )?;

    // Derived calculation
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-CALC-01".into(),
        source: SourceRef::Source("SRC-CALC-01".into()),
        record_type: EvidenceRecordType::DerivedCalculation,
        epistemic_class: EpistemicClass::DerivedCalculation,
        content: EvidenceContent::Structured {
            fields: vec![
                ("method".into(), "voltage_drop_window_v1".into()),
                ("inputs".into(), "EV-MEAS-01,EV-MAINT-01".into()),
                ("window_start_unix".into(), "4078620000".into()),
                ("window_end_unix".into(), "4078640000".into()),
                ("units".into(), "s".into()),
            ],
        },
        original_wording: Some(
            "Failure window calculated from voltage drop after last clear maintenance note".into(),
        ),
        event_time: FieldPresence::Known(TemporalQualifier::BoundedInterval {
            start: TimeInstant::unix_utc(4_078_620_000),
            end_inclusive: TimeInstant::unix_utc(4_078_640_000),
        }),
        observation_time: FieldPresence::NotApplicable {
            notes: Some("Calculation, not an observation".into()),
        },
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_800_000),
        }),
        location: FieldPresence::NotApplicable { notes: None },
        collection_method: Some("voltage_drop_window_v1".into()),
        uncertainty_notes: Some("Window inherits approximate constraints from inputs".into()),
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: Some("analyst-synth".into()),
        revision_time: None,
        digest: None,
    })?;

    cat.insert_edge(ProvenanceEdge::new(
        EntityRef::evidence("EV-CALC-01"),
        EntityRef::evidence("EV-MEAS-01"),
        ProvenanceRelation::DerivedFrom,
    ))?;
    cat.insert_edge(ProvenanceEdge::new(
        EntityRef::evidence("EV-CALC-01"),
        EntityRef::evidence("EV-MAINT-01"),
        ProvenanceRelation::DerivedFrom,
    ))?;

    // Missing inspection — documentary gap, NOT negative observation
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-GAP-INSP".into(),
        source: SourceRef::Source("SRC-INSP-MISSING".into()),
        record_type: EvidenceRecordType::DocumentaryGap,
        epistemic_class: EpistemicClass::Unknown,
        content: EvidenceContent::Empty {
            reason: FieldPresence::NotRecorded {
                notes: Some(
                    "Scheduled inspection form was never filed; absence of form is a documentary gap"
                        .into(),
                ),
            },
        },
        original_wording: None,
        event_time: FieldPresence::NotRecorded {
            notes: Some("No completed inspection to timestamp".into()),
        },
        observation_time: FieldPresence::NotRecorded { notes: None },
        recording_time: FieldPresence::SourceUnavailable {
            notes: Some("Source unavailable".into()),
        },
        location: FieldPresence::NotRecorded { notes: None },
        collection_method: None,
        uncertainty_notes: Some(
            "Missing evidence must not become evidence of absence".into(),
        ),
        unknown_fields: vec![
            "event_time".into(),
            "observation_time".into(),
            "findings".into(),
        ],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // Documented negative search finding
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-SEARCH-NEG".into(),
        source: SourceRef::Source("SRC-SEARCH-01".into()),
        record_type: EvidenceRecordType::NegativeFinding,
        epistemic_class: EpistemicClass::DirectRecordedObservation,
        content: EvidenceContent::Empty {
            reason: FieldPresence::NegativeObservation {
                observational_context: "Investigator walked the marked outer perimeter \
                     (flagged stakes P1–P8) between 07:00–07:40 station clock and recorded \
                     no visible footprints in fresh snow on that path"
                    .into(),
                notes: Some(
                    "Negative observation with explicit search process — not a documentary gap"
                        .into(),
                ),
            },
        },
        original_wording: Some(
            "Searched marked perimeter P1–P8; no visible footprints recorded.".into(),
        ),
        event_time: FieldPresence::Known(TemporalQualifier::BoundedInterval {
            start: TimeInstant::unix_utc(4_078_655_000),
            end_inclusive: TimeInstant::unix_utc(4_078_657_400),
        }),
        observation_time: FieldPresence::Known(TemporalQualifier::BoundedInterval {
            start: TimeInstant::unix_utc(4_078_655_000),
            end_inclusive: TimeInstant::unix_utc(4_078_657_400),
        }),
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_658_000),
        }),
        location: FieldPresence::Known(LocationQualifier::NamedUnresolved {
            name: "Outer perimeter P1–P8".into(),
            notes: None,
        }),
        collection_method: Some(
            "Visual walk-search of marked perimeter; daylight; snow surface inspection".into(),
        ),
        uncertainty_notes: Some(
            "No detection ≠ proof no footprints existed elsewhere or earlier".into(),
        ),
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // Hypothesis — must stay hypothetical
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-HYP-01".into(),
        source: SourceRef::Source("SRC-HYP-01".into()),
        record_type: EvidenceRecordType::Hypothesis,
        epistemic_class: EpistemicClass::HypotheticalAssumption,
        content: EvidenceContent::Text {
            body: "Hypothesis: ice load on feed line caused overnight shutdown.".into(),
        },
        original_wording: Some("Possible explanation: ice load on the external feed line.".into()),
        event_time: FieldPresence::Unknown { notes: None },
        observation_time: FieldPresence::NotApplicable {
            notes: Some("Hypothesis is not an observation".into()),
        },
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_900_000),
        }),
        location: FieldPresence::Unknown { notes: None },
        collection_method: None,
        uncertainty_notes: Some(
            "Compatible with some records; remains hypothetical — not promoted to observation"
                .into(),
        ),
        unknown_fields: vec!["supporting_physical_proof".into()],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // Exact vs approximate spatial samples for tests
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-LOC-EXACT".into(),
        source: SourceRef::Source("SRC-SEARCH-01".into()),
        record_type: EvidenceRecordType::Observation,
        epistemic_class: EpistemicClass::DirectRecordedObservation,
        content: EvidenceContent::Text {
            body: "Stake P1 position logged.".into(),
        },
        original_wording: None,
        event_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_655_100),
        }),
        observation_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_655_100),
        }),
        recording_time: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_655_100),
        }),
        location: FieldPresence::Known(LocationQualifier::Exact {
            x: 0.0,
            y: 0.0,
            z: Some(0.0),
            crs: CoordinateRef::NullwakeLocalMetres,
            units: "m".into(),
        }),
        collection_method: Some("Tape from datum stake".into()),
        uncertainty_notes: None,
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // --- Claims ---

    // Conflicting exclusive categorical: power state overnight
    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-POWER-A".into(),
        subject: "station_power_overnight".into(),
        claim_type: ClaimType::Categorical,
        value: ClaimValue::Categorical {
            value: "shutdown".into(),
            exclusive: true,
        },
        context: Some("overnight_14_15_mar_2099".into()),
        time_qualifier: FieldPresence::Approximate {
            value: TemporalQualifier::Approximate {
                description: "sometime after sunset".into(),
                anchor: None,
            },
            notes: None,
        },
        location_qualifier: FieldPresence::Unknown { notes: None },
        units: None,
        supporting_evidence: vec!["EV-WIT-A".into()],
        disputing_evidence: vec![],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::ReportedSecondhand,
            method: Some("extracted from witness statement".into()),
            notes: Some("Status=reported: evidentiary description, not objective truth".into()),
        },
        status: ClaimStatus::Reported,
        measurement_conditions: None,
        freeform_notes: Some("Witness A report".into()),
        supersedes: None,
        digest: None,
    })?;

    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-POWER-B".into(),
        subject: "station_power_overnight".into(),
        claim_type: ClaimType::Categorical,
        value: ClaimValue::Categorical {
            value: "powered".into(),
            exclusive: true,
        },
        context: Some("overnight_14_15_mar_2099".into()),
        time_qualifier: FieldPresence::Known(TemporalQualifier::BoundedInterval {
            start: TimeInstant::unix_utc(4_078_620_000),
            end_inclusive: TimeInstant::unix_utc(4_078_640_000),
        }),
        location_qualifier: FieldPresence::Unknown { notes: None },
        units: None,
        supporting_evidence: vec!["EV-WIT-B".into()],
        disputing_evidence: vec![],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::ReportedSecondhand,
            method: Some("extracted from witness statement".into()),
            notes: None,
        },
        status: ClaimStatus::Disputed,
        measurement_conditions: None,
        freeform_notes: Some("Witness B report; conflicts with CL-POWER-A".into()),
        supersedes: None,
        digest: None,
    })?;

    // Interpretation claim derived from calc — stays interpretation
    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-FAIL-WINDOW".into(),
        subject: "equipment_failure_window".into(),
        claim_type: ClaimType::Temporal,
        value: ClaimValue::Temporal {
            qualifier: TemporalQualifier::BoundedInterval {
                start: TimeInstant::unix_utc(4_078_620_000),
                end_inclusive: TimeInstant::unix_utc(4_078_640_000),
            },
        },
        context: Some("derived_voltage_drop_window_v1".into()),
        time_qualifier: FieldPresence::Known(TemporalQualifier::BoundedInterval {
            start: TimeInstant::unix_utc(4_078_620_000),
            end_inclusive: TimeInstant::unix_utc(4_078_640_000),
        }),
        location_qualifier: FieldPresence::NotApplicable { notes: None },
        units: Some("s".into()),
        supporting_evidence: vec![
            "EV-CALC-01".into(),
            "EV-MEAS-01".into(),
            "EV-MAINT-01".into(),
        ],
        disputing_evidence: vec![],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::Interpretation,
            method: Some("voltage_drop_window_v1".into()),
            notes: Some("Interpretation from derived calculation; not a direct observation".into()),
        },
        status: ClaimStatus::Supported,
        measurement_conditions: None,
        freeform_notes: None,
        supersedes: None,
        digest: None,
    })?;

    cat.insert_edge(ProvenanceEdge::new(
        EntityRef::claim("CL-FAIL-WINDOW"),
        EntityRef::evidence("EV-CALC-01"),
        ProvenanceRelation::DerivedFrom,
    ))?;

    // Hypothesis claim — unresolved, not promoted
    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-HYP-ICE".into(),
        subject: "shutdown_cause".into(),
        claim_type: ClaimType::Categorical,
        value: ClaimValue::Categorical {
            value: "ice_load_on_feed_line".into(),
            exclusive: false,
        },
        context: Some("hypothetical_explanations".into()),
        time_qualifier: FieldPresence::Unknown { notes: None },
        location_qualifier: FieldPresence::Unknown { notes: None },
        units: None,
        supporting_evidence: vec!["EV-HYP-01".into()],
        disputing_evidence: vec![],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::HypotheticalAssumption,
            method: None,
            notes: Some("Remains unresolved; no confidence score assigned".into()),
        },
        status: ClaimStatus::Unresolved,
        measurement_conditions: None,
        freeform_notes: None,
        supersedes: None,
        digest: None,
    })?;

    // Boolean presence: footprints — positive vs negative over same scope
    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-FOOT-NEG".into(),
        subject: "visible_footprints".into(),
        claim_type: ClaimType::BooleanPresence,
        value: ClaimValue::Boolean {
            value: false,
            scope: "marked_perimeter_P1_P8_morning_15_mar".into(),
        },
        context: Some("perimeter_search".into()),
        time_qualifier: FieldPresence::Known(TemporalQualifier::BoundedInterval {
            start: TimeInstant::unix_utc(4_078_655_000),
            end_inclusive: TimeInstant::unix_utc(4_078_657_400),
        }),
        location_qualifier: FieldPresence::Known(LocationQualifier::NamedUnresolved {
            name: "Outer perimeter P1–P8".into(),
            notes: None,
        }),
        units: None,
        supporting_evidence: vec!["EV-SEARCH-NEG".into()],
        disputing_evidence: vec![],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::DirectRecordedObservation,
            method: Some("negative search finding".into()),
            notes: None,
        },
        status: ClaimStatus::Supported,
        measurement_conditions: None,
        freeform_notes: None,
        supersedes: None,
        digest: None,
    })?;

    // Measurement claims for compatibility tests (same time overlapping unc = compatible)
    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-V-A".into(),
        subject: "rail_voltage".into(),
        claim_type: ClaimType::Measurement,
        value: ClaimValue::Number {
            value: 48.2,
            units: "V".into(),
            uncertainty_absolute: Some(0.5),
        },
        context: Some("channel_A_t0".into()),
        time_qualifier: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_627_200),
        }),
        location_qualifier: FieldPresence::NotRecorded { notes: None },
        units: Some("V".into()),
        supporting_evidence: vec!["EV-MEAS-01".into()],
        disputing_evidence: vec![],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::Measurement,
            method: Some("logger".into()),
            notes: None,
        },
        status: ClaimStatus::Supported,
        measurement_conditions: Some("channel A, indoor enclosure".into()),
        freeform_notes: Some("narrative only; not used for conflict comparison".into()),
        supersedes: None,
        digest: None,
    })?;

    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-V-B".into(),
        subject: "rail_voltage".into(),
        claim_type: ClaimType::Measurement,
        value: ClaimValue::Number {
            value: 48.0,
            units: "V".into(),
            uncertainty_absolute: Some(0.5),
        },
        context: Some("channel_A_t0".into()),
        time_qualifier: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_627_200),
        }),
        location_qualifier: FieldPresence::NotRecorded { notes: None },
        units: Some("V".into()),
        supporting_evidence: vec!["EV-MEAS-01-CORR".into()],
        disputing_evidence: vec![],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::Measurement,
            method: Some("corrected logger read".into()),
            notes: None,
        },
        status: ClaimStatus::Supported,
        measurement_conditions: Some("channel A, indoor enclosure".into()),
        freeform_notes: Some("different freeform text must not affect comparison".into()),
        supersedes: None,
        digest: None,
    })?;

    // Time-separated measurements — not contradictory
    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-V-T1".into(),
        subject: "rail_voltage".into(),
        claim_type: ClaimType::Measurement,
        value: ClaimValue::Number {
            value: 48.2,
            units: "V".into(),
            uncertainty_absolute: Some(0.1),
        },
        context: Some("channel_A_series".into()),
        time_qualifier: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_627_200),
        }),
        location_qualifier: FieldPresence::NotRecorded { notes: None },
        units: Some("V".into()),
        supporting_evidence: vec!["EV-MEAS-01".into()],
        disputing_evidence: vec![],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::Measurement,
            method: None,
            notes: None,
        },
        status: ClaimStatus::Supported,
        measurement_conditions: Some("channel A series".into()),
        freeform_notes: Some("t=t0".into()),
        supersedes: None,
        digest: None,
    })?;

    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-V-T2".into(),
        subject: "rail_voltage".into(),
        claim_type: ClaimType::Measurement,
        value: ClaimValue::Number {
            value: 12.0,
            units: "V".into(),
            uncertainty_absolute: Some(0.1),
        },
        context: Some("channel_A_series".into()),
        time_qualifier: FieldPresence::Known(TemporalQualifier::Exact {
            instant: TimeInstant::unix_utc(4_078_630_800),
        }),
        location_qualifier: FieldPresence::NotRecorded { notes: None },
        units: Some("V".into()),
        supporting_evidence: vec!["EV-MEAS-01".into()],
        disputing_evidence: vec![],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::Measurement,
            method: None,
            notes: None,
        },
        status: ClaimStatus::Supported,
        measurement_conditions: Some("channel A series".into()),
        freeform_notes: Some("t=t1 later".into()),
        supersedes: None,
        digest: None,
    })?;

    cat.with_digest()
}

fn source(
    id: &str,
    category: SourceCategory,
    title: &str,
    originator: Option<&str>,
    accessibility: AccessibilityStatus,
    parents: &[&str],
    notes: Option<&str>,
) -> Result<SourceRecord> {
    SourceRecord {
        schema_version: SOURCE_SCHEMA_VERSION.into(),
        source_id: id.into(),
        category,
        title: title.into(),
        originator: originator.map(|s| s.into()),
        creation: FieldPresence::Known("2099-03 (synthetic)".into()),
        acquisition_date: FieldPresence::Known("synthetic-fixture".into()),
        original_reference: Some(format!("synthetic://case-syn-001/{id}")),
        document_locator: Some(format!("fixtures/CASE-SYN-001/{id}")),
        source_language: Some("en".into()),
        content_digest: None,
        parent_sources: parents.iter().map(|s| (*s).to_string()).collect(),
        provenance_notes: notes.map(|s| s.into()),
        accessibility,
        record_digest: None,
    }
    .with_digest()
}
