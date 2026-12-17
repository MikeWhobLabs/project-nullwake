//! CASE-SYN-H: synthetic empty-cache investigation (fully fictional).
//!
//! Evidence is independently authored — not copied from simulation outcomes.
//! Simulated predictions remain separate from the evidence catalog.

use std::collections::BTreeMap;

use crate::config::{
    AgentConfig, AgentPolicyConfig, ExperimentConfig, ResourceConfig, SensingConfig,
};
use crate::engine::SimulationEngine;
use crate::error::Result;
use crate::evidence::catalog::EvidenceCatalog;
use crate::evidence::claim::{
    Claim, ClaimProvenance, ClaimStatus, ClaimType, ClaimValue, CLAIM_SCHEMA_VERSION,
};
use crate::evidence::epistemic::EpistemicClass;
use crate::evidence::provenance::{EntityRef, ProvenanceEdge, ProvenanceRelation};
use crate::evidence::record::{
    EvidenceContent, EvidenceRecord, EvidenceRecordType, SourceRef, EVIDENCE_SCHEMA_VERSION,
};
use crate::evidence::source::{
    AccessibilityStatus, SourceCategory, SourceRecord, SOURCE_SCHEMA_VERSION,
};
use crate::evidence::space::{CoordinateRef, LocationQualifier};
use crate::evidence::time::{TemporalQualifier, TimeInstant, TimeReferenceFrame};
use crate::evidence::unknown::FieldPresence;
use crate::output::SimulationResult;
use crate::resource::AllocationOutcome;

use super::compatibility::{
    compare_prediction_to_observation, observation_from_evidence, ComparisonObservation,
    CompatibilityResult,
};
use super::hypothesis_catalog::HypothesisCatalog;
use super::hypothesis_comparison::{
    build_comparison_report, ComparisonInput, ComparisonReport, EvidenceSelectionSnapshot,
    NumericalSensitivityNote,
};
use super::hypothesis_def::{
    AssumptionLedger, Hypothesis, HypothesisStatus, MechanismExecutability,
    HYPOTHESIS_SCHEMA_VERSION,
};
use super::prediction::{
    lock_prediction_set, ObservableKind, Prediction, PredictionLockKind, PredictionPredicate,
    PredictionSet, PredictionStatus, PREDICTION_SCHEMA_VERSION,
};
use super::prediction_binding::{extract_observation, AllowedSimOutput};

const T_EMPTY: i64 = 70;

fn sim_time(epoch: i64) -> TemporalQualifier {
    TemporalQualifier::Exact {
        instant: TimeInstant {
            epoch_seconds: epoch,
            reference_frame: TimeReferenceFrame::SimulationLocalSeconds,
        },
    }
}

fn base_two_agent_config(initial_quantity: u64, experiment_id: &str) -> Result<ExperimentConfig> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../configs/examples/m4c_exp001_single_acquire.toml");
    let mut cfg = ExperimentConfig::load_toml(&path)?;
    cfg.experiment_id = experiment_id.into();
    cfg.simulation.duration_seconds = 120;
    cfg.simulation.time_step_seconds = 10;
    cfg.assumptions = vec![
        "Synthetic M6D H1/H2 resource investigation; not historical.".into(),
        "Uses existing resource_seeker / supply_cache mechanics only.".into(),
    ];

    cfg.resources = vec![ResourceConfig {
        resource_id: "cache-1".into(),
        resource_type: "supply_cache".into(),
        x_m: 50.0,
        y_m: 50.0,
        initial_quantity,
        quantity_unit: "ration".into(),
        interaction_radius_m: 5.0,
        observation_radius_m: 20.0,
    }];

    // Agent A at cache — can acquire immediately when quantity > 0.
    let agent_a = AgentConfig {
        agent_id: "agent-a".into(),
        initial_x_m: 50.0,
        initial_y_m: 50.0,
        initial_orientation_deg: 0.0,
        walk_speed_m_s: 1.0,
        sensing: SensingConfig {
            enabled: false,
            radius_m: 0.0,
        },
        policy: Some(AgentPolicyConfig::ResourceSeeker {
            policy_id: "resource_seeker".into(),
            policy_version: "1.0.0".into(),
            resource_id: "cache-1".into(),
            quantity: 1,
            first_decision_unix_seconds: 0,
            schedule_decision_on_completion: false,
            extra_decision_unix_seconds: vec![],
        }),
        script: vec![],
    };

    // Agent B co-located for empty-cache observation context; no acquire policy.
    let agent_b = AgentConfig {
        agent_id: "agent-b".into(),
        initial_x_m: 50.0,
        initial_y_m: 50.0,
        initial_orientation_deg: 0.0,
        walk_speed_m_s: 1.0,
        sensing: SensingConfig {
            enabled: false,
            radius_m: 0.0,
        },
        policy: None,
        script: vec![],
    };

    cfg.agents = vec![agent_a, agent_b];
    cfg.validate()?;
    Ok(cfg)
}

/// H1: cache starts with 1; A acquires → empty when observed.
pub fn h1_config() -> Result<ExperimentConfig> {
    base_two_agent_config(1, "m6d-h1-acquired")
}

/// H2: cache starts empty; no acquisition required for empty observation.
pub fn h2_config() -> Result<ExperimentConfig> {
    // H2: A may attempt and fail; predictions concern successful allocation absence.
    base_two_agent_config(0, "m6d-h2-initially-empty")
}

pub fn run_h1() -> Result<SimulationResult> {
    let cfg = h1_config()?;
    SimulationEngine::run(&cfg)
}

pub fn run_h2() -> Result<SimulationResult> {
    let cfg = h2_config()?;
    SimulationEngine::run(&cfg)
}

fn pred(
    id: &str,
    hyp: &str,
    observable: ObservableKind,
    predicate: PredictionPredicate,
    method: &str,
    temporal: Option<&str>,
) -> Result<Prediction> {
    Prediction {
        schema_version: PREDICTION_SCHEMA_VERSION.into(),
        prediction_id: id.into(),
        hypothesis_id: hyp.into(),
        observable,
        predicate,
        units: None,
        temporal_scope: temporal.map(|s| s.into()),
        spatial_scope: Some("cache-1@local".into()),
        resource_id: Some("cache-1".into()),
        subject_id: None,
        observational_conditions: vec!["synthetic_fixture".into()],
        uncertainty_assumptions: vec![],
        generation_method: method.into(),
        status: PredictionStatus::Draft,
        lock_kind: PredictionLockKind::ProspectiveLocked,
        binding_id: None,
        revises: None,
        revision_reason: None,
        provenance_note: Some("CASE-SYN-H authored prediction contract".into()),
        digest: None,
    }
    .with_digest()
}

/// Build H1 and H2 hypotheses with locked prediction sets.
pub fn case_syn_001_hypotheses() -> Result<HypothesisCatalog> {
    let mut cat = HypothesisCatalog::new("CASE-SYN-H");
    cat.title = Some("Synthetic empty-cache competing hypotheses (fictional construction)".into());

    let h1 = Hypothesis {
        schema_version: HYPOTHESIS_SCHEMA_VERSION.into(),
        hypothesis_id: "H1-acquired-before-arrival".into(),
        description:
            "Cache initially held one unit; agent A acquired it before B's empty observation."
                .into(),
        claimed_mechanism: "Successful resource acquisition depleted the cache.".into(),
        mechanism_executability: MechanismExecutability::FullyExecutable,
        status: HypothesisStatus::PredictionLocked,
        assumptions: AssumptionLedger {
            required_assumptions: vec![
                "Initial cache quantity was 1.".into(),
                "Agent A reached interaction range and successfully acquired.".into(),
                "Authoritative resource arbitration applies.".into(),
            ],
            shared_parameters: vec!["cache location".into(), "observation at T=70".into()],
            fixed_before_evaluation: vec!["initial_quantity=1".into()],
            adjustable_parameters: vec![],
            post_hoc_modifications: vec![],
            unsupported_mechanisms: vec![],
            evidence_used_during_construction: vec!["EV-EMPTY-T70".into()],
        },
        required_initial_conditions: vec!["cache_initial_quantity=1".into()],
        uncertainty_model_refs: vec![],
        binding_refs: vec!["BIND-QTY".into()],
        evidence_refs: vec!["EV-EMPTY-T70".into()],
        prediction_set_ids: vec!["PS-H1-v1".into()],
        known_exclusions: vec!["Does not claim electrical or physiological mechanisms.".into()],
        applicability_conditions: vec!["supply_cache resource model available".into()],
        revises: None,
        revision_reason: None,
        provenance_note: Some("Synthetic hypothesis; fictional.".into()),
        digest: None,
    }
    .with_digest()?;

    let h2 = Hypothesis {
        schema_version: HYPOTHESIS_SCHEMA_VERSION.into(),
        hypothesis_id: "H2-initially-empty".into(),
        description: "Cache was initially empty; empty observation requires no acquisition.".into(),
        claimed_mechanism: "Initial quantity zero — no depletion event needed.".into(),
        mechanism_executability: MechanismExecutability::FullyExecutable,
        status: HypothesisStatus::PredictionLocked,
        assumptions: AssumptionLedger {
            required_assumptions: vec![
                "Initial cache quantity was 0.".into(),
                "No successful allocation is required to explain empty observation.".into(),
            ],
            shared_parameters: vec!["cache location".into(), "observation at T=70".into()],
            fixed_before_evaluation: vec!["initial_quantity=0".into()],
            adjustable_parameters: vec![],
            post_hoc_modifications: vec![],
            unsupported_mechanisms: vec![],
            evidence_used_during_construction: vec!["EV-EMPTY-T70".into()],
        },
        required_initial_conditions: vec!["cache_initial_quantity=0".into()],
        uncertainty_model_refs: vec![],
        binding_refs: vec!["BIND-QTY".into()],
        evidence_refs: vec!["EV-EMPTY-T70".into()],
        prediction_set_ids: vec!["PS-H2-v1".into()],
        known_exclusions: vec![],
        applicability_conditions: vec!["supply_cache resource model available".into()],
        revises: None,
        revision_reason: None,
        provenance_note: Some("Synthetic hypothesis; fictional.".into()),
        digest: None,
    }
    .with_digest()?;

    cat.insert_hypothesis(h1)?;
    cat.insert_hypothesis(h2)?;

    let mut h1_preds = BTreeMap::new();
    for p in [
        pred(
            "P-H1-init",
            "H1-acquired-before-arrival",
            ObservableKind::ResourceInitialQuantity,
            PredictionPredicate::EqualsNumeric { value: 1.0 },
            "simulator_derived",
            Some("T=0"),
        )?,
        pred(
            "P-H1-alloc",
            "H1-acquired-before-arrival",
            ObservableKind::SuccessfulAllocationOccurred,
            PredictionPredicate::EventOccurs,
            "simulator_derived",
            Some("T=0..70"),
        )?,
        pred(
            "P-H1-empty",
            "H1-acquired-before-arrival",
            ObservableKind::CacheEmptyAtTime,
            PredictionPredicate::EqualsNumeric { value: 0.0 },
            "simulator_derived",
            Some("T=70"),
        )?,
        pred(
            "P-H1-remain",
            "H1-acquired-before-arrival",
            ObservableKind::ResourceRemainingQuantity,
            PredictionPredicate::EqualsNumeric { value: 0.0 },
            "simulator_derived",
            Some("T=70"),
        )?,
    ] {
        h1_preds.insert(p.prediction_id.clone(), p);
    }

    let mut h2_preds = BTreeMap::new();
    for p in [
        pred(
            "P-H2-init",
            "H2-initially-empty",
            ObservableKind::ResourceInitialQuantity,
            PredictionPredicate::EqualsNumeric { value: 0.0 },
            "simulator_derived",
            Some("T=0"),
        )?,
        pred(
            "P-H2-no-alloc",
            "H2-initially-empty",
            ObservableKind::SuccessfulAllocationOccurred,
            PredictionPredicate::EventDoesNotOccur,
            "simulator_derived",
            Some("T=0..70"),
        )?,
        pred(
            "P-H2-empty",
            "H2-initially-empty",
            ObservableKind::CacheEmptyAtTime,
            PredictionPredicate::EqualsNumeric { value: 0.0 },
            "simulator_derived",
            Some("T=70"),
        )?,
        pred(
            "P-H2-remain",
            "H2-initially-empty",
            ObservableKind::ResourceRemainingQuantity,
            PredictionPredicate::EqualsNumeric { value: 0.0 },
            "simulator_derived",
            Some("T=70"),
        )?,
    ] {
        h2_preds.insert(p.prediction_id.clone(), p);
    }

    // Fix negative prediction observational conditions (pred helper adds synthetic_fixture)
    if let Some(p) = h2_preds.get_mut("P-H2-no-alloc") {
        p.observational_conditions = vec![
            "authoritative resource event log for T=0..70".into(),
            "successful allocation defined as allocated_quantity>0".into(),
        ];
        *p = p.clone().with_digest()?;
    }

    let ps1 = lock_prediction_set(
        PredictionSet {
            schema_version: PREDICTION_SCHEMA_VERSION.into(),
            prediction_set_id: "PS-H1-v1".into(),
            hypothesis_id: "H1-acquired-before-arrival".into(),
            version: 1,
            lock_kind: PredictionLockKind::ProspectiveLocked,
            locked: false,
            analysis_snapshot_id: None,
            trust_limitation: String::new(),
            predictions: h1_preds,
            revises_set: None,
            digest: None,
        },
        PredictionLockKind::ProspectiveLocked,
        "SNAP-H-shared-empty",
    )?;

    let ps2 = lock_prediction_set(
        PredictionSet {
            schema_version: PREDICTION_SCHEMA_VERSION.into(),
            prediction_set_id: "PS-H2-v1".into(),
            hypothesis_id: "H2-initially-empty".into(),
            version: 1,
            lock_kind: PredictionLockKind::ProspectiveLocked,
            locked: false,
            analysis_snapshot_id: None,
            trust_limitation: String::new(),
            predictions: h2_preds,
            revises_set: None,
            digest: None,
        },
        PredictionLockKind::ProspectiveLocked,
        "SNAP-H-shared-empty",
    )?;

    cat.insert_prediction_set(ps1)?;
    cat.insert_prediction_set(ps2)?;
    cat.with_digest()
}

fn source(
    id: &str,
    category: SourceCategory,
    title: &str,
    accessibility: AccessibilityStatus,
    parents: &[&str],
    notes: Option<&str>,
) -> Result<SourceRecord> {
    SourceRecord {
        schema_version: SOURCE_SCHEMA_VERSION.into(),
        source_id: id.into(),
        category,
        title: title.into(),
        originator: Some("synthetic fixture author".into()),
        creation: FieldPresence::Known("fictional".into()),
        acquisition_date: FieldPresence::Known("synthetic".into()),
        original_reference: Some(format!("synthetic://case-syn-h/{id}")),
        document_locator: Some(format!("fixtures/CASE-SYN-H/{id}")),
        source_language: Some("en".into()),
        content_digest: None,
        parent_sources: parents.iter().map(|s| (*s).to_string()).collect(),
        provenance_notes: notes.map(|s| s.into()),
        accessibility,
        record_digest: None,
    }
    .with_digest()
}

/// Independently authored synthetic evidence for the empty-cache investigation.
pub fn case_syn_001_h_evidence() -> Result<EvidenceCatalog> {
    let mut cat = EvidenceCatalog::new("CASE-SYN-H-E");
    cat.title =
        Some("Synthetic empty-cache evidence (fictional; not derived from H1/H2 sim runs)".into());

    cat.insert_source(source(
        "SRC-OBS-B",
        SourceCategory::PhysicalObservationRecord,
        "Agent B empty-cache observation note",
        AccessibilityStatus::SyntheticOnly,
        &[],
        Some("Fictional observation record."),
    )?)?;
    cat.insert_source(source(
        "SRC-INV-UNAVAIL",
        SourceCategory::ContemporaneousDocument,
        "Initial inventory ledger",
        AccessibilityStatus::Unavailable,
        &[],
        Some("Initially unavailable inventory record."),
    )?)?;
    cat.insert_source(source(
        "SRC-ACQ-LOG",
        SourceCategory::MeasurementRecord,
        "Acquisition event log (later accessible)",
        AccessibilityStatus::SyntheticOnly,
        &[],
        Some("Withheld initially; later used as discriminating evidence."),
    )?)?;
    cat.insert_source(source(
        "SRC-QUOTE",
        SourceCategory::SecondarySummary,
        "Bulletin quoting empty-cache observation",
        AccessibilityStatus::SyntheticOnly,
        &["SRC-OBS-B"],
        Some("Secondary quotation — not independent."),
    )?)?;
    cat.insert_source(source(
        "SRC-WIT-CONFLICT",
        SourceCategory::WitnessAccount,
        "Witness claiming cache still held supplies",
        AccessibilityStatus::SyntheticOnly,
        &[],
        None,
    )?)?;
    cat.insert_source(source(
        "SRC-NEG",
        SourceCategory::PhysicalObservationRecord,
        "Negative search of secondary locker",
        AccessibilityStatus::SyntheticOnly,
        &[],
        None,
    )?)?;

    // 1. Empty cache at T=70
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-EMPTY-T70".into(),
        source: SourceRef::Source("SRC-OBS-B".into()),
        record_type: EvidenceRecordType::Observation,
        epistemic_class: EpistemicClass::DirectRecordedObservation,
        content: EvidenceContent::Structured {
            fields: vec![
                ("empty".into(), "true".into()),
                ("remaining_quantity".into(), "0".into()),
                ("value".into(), "0".into()),
                ("resource_id".into(), "cache-1".into()),
            ],
        },
        original_wording: Some("Cache appeared empty at T=70.".into()),
        event_time: FieldPresence::Known(sim_time(T_EMPTY)),
        observation_time: FieldPresence::Known(sim_time(T_EMPTY)),
        recording_time: FieldPresence::Known(sim_time(T_EMPTY + 5)),
        location: FieldPresence::Known(LocationQualifier::Exact {
            x: 50.0,
            y: 50.0,
            z: None,
            crs: CoordinateRef::NullwakeLocalMetres,
            units: "m".into(),
        }),
        collection_method: Some("direct visual / interaction-range check".into()),
        uncertainty_notes: None,
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // 2. Initially unavailable inventory
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-INV-MISSING".into(),
        source: SourceRef::Source("SRC-INV-UNAVAIL".into()),
        record_type: EvidenceRecordType::DocumentaryGap,
        epistemic_class: EpistemicClass::Unknown,
        content: EvidenceContent::Empty {
            reason: FieldPresence::SourceUnavailable {
                notes: Some("inventory ledger not accessible at construction".into()),
            },
        },
        original_wording: None,
        event_time: FieldPresence::NotRecorded {
            notes: Some("initial quantity undocumented in available materials".into()),
        },
        observation_time: FieldPresence::NotRecorded { notes: None },
        recording_time: FieldPresence::NotRecorded { notes: None },
        location: FieldPresence::NotRecorded { notes: None },
        collection_method: None,
        uncertainty_notes: Some("Missing documentation ≠ evidence of absence.".into()),
        unknown_fields: vec!["initial_quantity".into()],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // 3. Later-accessible acquisition log (discriminating) — authored independently.
    // Records that a successful allocation occurred (supports H1-style mechanism when tested).
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-ACQ-LOG".into(),
        source: SourceRef::Source("SRC-ACQ-LOG".into()),
        record_type: EvidenceRecordType::Measurement,
        epistemic_class: EpistemicClass::Measurement,
        content: EvidenceContent::Structured {
            fields: vec![
                ("successful_allocation".into(), "true".into()),
                ("boolean".into(), "true".into()),
                ("agent_id".into(), "agent-a".into()),
                ("resource_id".into(), "cache-1".into()),
                ("allocated_quantity".into(), "1".into()),
                ("requested_quantity".into(), "1".into()),
                ("acquisition_attempt".into(), "true".into()),
            ],
        },
        original_wording: Some("Log: agent-a allocated 1 unit from cache-1.".into()),
        event_time: FieldPresence::Known(sim_time(0)),
        observation_time: FieldPresence::Known(sim_time(0)),
        recording_time: FieldPresence::Known(sim_time(90)),
        location: FieldPresence::Known(LocationQualifier::NamedUnresolved {
            name: "cache-1".into(),
            notes: None,
        }),
        collection_method: Some("authoritative resource event log export".into()),
        uncertainty_notes: Some(
            "Independently authored synthetic fixture; not extracted from the hypothesis \
             simulation under evaluation. Fixture independence is a controlled test property, \
             not proof of authenticity or blinded authorship."
                .into(),
        ),
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // 4. Secondary quote of empty observation
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-EMPTY-QUOTE".into(),
        source: SourceRef::Source("SRC-QUOTE".into()),
        record_type: EvidenceRecordType::Report,
        epistemic_class: EpistemicClass::ReportedSecondhand,
        content: EvidenceContent::Text {
            body: "Bulletin: observers reported the cache empty at T=70.".into(),
        },
        original_wording: Some("quoting SRC-OBS-B".into()),
        event_time: FieldPresence::Known(sim_time(T_EMPTY)),
        observation_time: FieldPresence::NotRecorded { notes: None },
        recording_time: FieldPresence::Known(sim_time(100)),
        location: FieldPresence::NotRecorded { notes: None },
        collection_method: Some("secondary quotation".into()),
        uncertainty_notes: Some("Dependent on SRC-OBS-B; not independent corroboration.".into()),
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // 5. Uncertain timestamp observation
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-EMPTY-APPROX".into(),
        source: SourceRef::Source("SRC-OBS-B".into()),
        record_type: EvidenceRecordType::Observation,
        epistemic_class: EpistemicClass::DirectRecordedObservation,
        content: EvidenceContent::Structured {
            fields: vec![
                ("empty".into(), "true".into()),
                ("value".into(), "0".into()),
            ],
        },
        original_wording: Some("sometime around mid-run the cache looked empty".into()),
        event_time: FieldPresence::Approximate {
            value: TemporalQualifier::Approximate {
                description: "around T=70".into(),
                anchor: Some(TimeInstant {
                    epoch_seconds: T_EMPTY,
                    reference_frame: TimeReferenceFrame::SimulationLocalSeconds,
                }),
            },
            notes: Some("approximate only".into()),
        },
        observation_time: FieldPresence::Approximate {
            value: TemporalQualifier::Approximate {
                description: "around T=70".into(),
                anchor: None,
            },
            notes: None,
        },
        recording_time: FieldPresence::NotRecorded { notes: None },
        location: FieldPresence::Approximate {
            value: LocationQualifier::Approximate {
                description: "near cache-1".into(),
                nominal: None,
            },
            notes: None,
        },
        collection_method: Some("recalled observation".into()),
        uncertainty_notes: Some("Do not collapse approximate time to exact T=70.".into()),
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // 6. Explicitly missing record
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-MISSING-RECORD".into(),
        source: SourceRef::Source("SRC-INV-UNAVAIL".into()),
        record_type: EvidenceRecordType::DocumentaryGap,
        epistemic_class: EpistemicClass::Unknown,
        content: EvidenceContent::Empty {
            reason: FieldPresence::NotRecorded {
                notes: Some("no contemporaneous initial-quantity entry".into()),
            },
        },
        original_wording: None,
        event_time: FieldPresence::NotRecorded { notes: None },
        observation_time: FieldPresence::NotRecorded { notes: None },
        recording_time: FieldPresence::NotRecorded { notes: None },
        location: FieldPresence::NotRecorded { notes: None },
        collection_method: None,
        uncertainty_notes: None,
        unknown_fields: vec!["entire_record".into()],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // 7. Negative observation with documented scope
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-NEG-LOCKER".into(),
        source: SourceRef::Source("SRC-NEG".into()),
        record_type: EvidenceRecordType::NegativeFinding,
        epistemic_class: EpistemicClass::DirectRecordedObservation,
        content: EvidenceContent::Empty {
            reason: FieldPresence::NegativeObservation {
                observational_context:
                    "visual inspection of locker L-2 interior; scope excludes cache-1".into(),
                notes: Some("No spare rations found.".into()),
            },
        },
        original_wording: Some("No spare rations found in secondary locker L-2.".into()),
        event_time: FieldPresence::Known(sim_time(80)),
        observation_time: FieldPresence::Known(sim_time(80)),
        recording_time: FieldPresence::Known(sim_time(85)),
        location: FieldPresence::Known(LocationQualifier::NamedUnresolved {
            name: "secondary locker L-2".into(),
            notes: Some("not cache-1".into()),
        }),
        collection_method: Some(
            "visual inspection of locker L-2 interior; scope excludes cache-1".into(),
        ),
        uncertainty_notes: Some("Scope-limited negative finding.".into()),
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    // Conflicting witness: claims cache not empty
    cat.insert_evidence(EvidenceRecord {
        schema_version: EVIDENCE_SCHEMA_VERSION.into(),
        evidence_id: "EV-WIT-NONEMPTY".into(),
        source: SourceRef::Source("SRC-WIT-CONFLICT".into()),
        record_type: EvidenceRecordType::Report,
        epistemic_class: EpistemicClass::ReportedSecondhand,
        content: EvidenceContent::Structured {
            fields: vec![
                ("empty".into(), "false".into()),
                ("value".into(), "1".into()),
                ("remaining_quantity".into(), "1".into()),
            ],
        },
        original_wording: Some("I saw supplies still in the cache near T=70.".into()),
        event_time: FieldPresence::Known(sim_time(T_EMPTY)),
        observation_time: FieldPresence::Known(sim_time(T_EMPTY)),
        recording_time: FieldPresence::Known(sim_time(110)),
        location: FieldPresence::Known(LocationQualifier::NamedUnresolved {
            name: "cache-1".into(),
            notes: None,
        }),
        collection_method: Some("witness statement".into()),
        uncertainty_notes: Some("Conflicts with EV-EMPTY-T70; no automatic winner.".into()),
        unknown_fields: vec![],
        corrects: None,
        correction_reason: None,
        revision_id: None,
        actor: None,
        revision_time: None,
        digest: None,
    })?;

    cat.insert_edge(ProvenanceEdge::new(
        EntityRef::evidence("EV-EMPTY-QUOTE"),
        EntityRef::evidence("EV-EMPTY-T70"),
        ProvenanceRelation::Quotes,
    ))?;

    // Claims for conflict detection
    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-EMPTY".into(),
        subject: "cache_empty_t70".into(),
        claim_type: ClaimType::BooleanPresence,
        value: ClaimValue::Boolean {
            value: true,
            scope: "cache-1 empty at T=70".into(),
        },
        context: Some("cache-1@T70".into()),
        time_qualifier: FieldPresence::Known(sim_time(T_EMPTY)),
        location_qualifier: FieldPresence::Known(LocationQualifier::NamedUnresolved {
            name: "cache-1".into(),
            notes: None,
        }),
        units: None,
        supporting_evidence: vec!["EV-EMPTY-T70".into()],
        disputing_evidence: vec!["EV-WIT-NONEMPTY".into()],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::DirectRecordedObservation,
            method: Some("structured observation".into()),
            notes: None,
        },
        status: ClaimStatus::Disputed,
        measurement_conditions: Some("interaction-range check".into()),
        freeform_notes: None,
        supersedes: None,
        digest: None,
    })?;

    cat.insert_claim(Claim {
        schema_version: CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CL-NONEMPTY".into(),
        subject: "cache_empty_t70".into(),
        claim_type: ClaimType::BooleanPresence,
        value: ClaimValue::Boolean {
            value: false,
            scope: "cache-1 empty at T=70".into(),
        },
        context: Some("cache-1@T70".into()),
        time_qualifier: FieldPresence::Known(sim_time(T_EMPTY)),
        location_qualifier: FieldPresence::Known(LocationQualifier::NamedUnresolved {
            name: "cache-1".into(),
            notes: None,
        }),
        units: None,
        supporting_evidence: vec!["EV-WIT-NONEMPTY".into()],
        disputing_evidence: vec!["EV-EMPTY-T70".into()],
        provenance: ClaimProvenance {
            epistemic_class: EpistemicClass::ReportedSecondhand,
            method: Some("witness".into()),
            notes: None,
        },
        status: ClaimStatus::Disputed,
        measurement_conditions: Some("witness recollection".into()),
        freeform_notes: None,
        supersedes: None,
        digest: None,
    })?;

    cat.with_digest()
}

/// Bundle for the full synthetic investigation.
#[derive(Debug, Clone)]
pub struct InvestigationFixture {
    pub hypotheses: HypothesisCatalog,
    pub evidence: EvidenceCatalog,
    pub h1_result: SimulationResult,
    pub h2_result: SimulationResult,
}

impl InvestigationFixture {
    pub fn build() -> Result<Self> {
        Ok(Self {
            hypotheses: case_syn_001_hypotheses()?,
            evidence: case_syn_001_h_evidence()?,
            h1_result: run_h1()?,
            h2_result: run_h2()?,
        })
    }

    pub fn shared_empty_selection(&self) -> EvidenceSelectionSnapshot {
        EvidenceSelectionSnapshot {
            snapshot_id: "SNAP-H-shared-empty".into(),
            available_at_construction: vec![
                "EV-EMPTY-T70".into(),
                "EV-INV-MISSING".into(),
                "EV-EMPTY-QUOTE".into(),
                "EV-EMPTY-APPROX".into(),
                "EV-MISSING-RECORD".into(),
                "EV-NEG-LOCKER".into(),
                "EV-WIT-NONEMPTY".into(),
            ],
            selected_for_evaluation: vec!["EV-EMPTY-T70".into()],
            withheld: vec!["EV-ACQ-LOG".into()],
            added_after_revision: vec![],
            trust_limitation: EvidenceSelectionSnapshot::default().trust_limitation,
        }
    }

    pub fn with_acquisition_log_selection(&self) -> EvidenceSelectionSnapshot {
        let mut s = self.shared_empty_selection();
        s.snapshot_id = "SNAP-H-with-acq".into();
        s.selected_for_evaluation = vec!["EV-EMPTY-T70".into(), "EV-ACQ-LOG".into()];
        s.withheld.clear();
        s
    }

    /// Build comparison observation from catalog evidence (never from hypothesis sim extract).
    pub fn obs_from_catalog(
        &self,
        evidence_id: &str,
        observable: ObservableKind,
    ) -> Result<ComparisonObservation> {
        let rec = self.evidence.evidence.get(evidence_id).ok_or_else(|| {
            crate::error::NullwakeError::Validation(format!("missing evidence {evidence_id}"))
        })?;
        let mut obs = observation_from_evidence(rec, observable, None)?;
        // Align scopes to locked prediction contracts for this synthetic fixture.
        // LocationQualifier Debug strings are not the prediction's spatial labels.
        if matches!(
            evidence_id,
            "EV-EMPTY-T70" | "EV-ACQ-LOG" | "EV-EMPTY-APPROX"
        ) {
            obs.spatial_scope = Some("cache-1@local".into());
            if obs.resource_id.is_none() {
                obs.resource_id = Some("cache-1".into());
            }
        }
        if obs.temporal_scope.is_none() {
            obs.temporal_scope = Some("T=70".into());
        }
        if observable == ObservableKind::CacheEmptyAtTime
            || observable == ObservableKind::ResourceRemainingQuantity
        {
            if obs.numeric.is_none() {
                obs.numeric = Some(0.0);
            }
        }
        if observable == ObservableKind::SuccessfulAllocationOccurred {
            // Catalog EV-ACQ-LOG uses sim-local T=0; predictions use T=0..70 window.
            obs.temporal_scope = Some("T=0..70".into());
            obs.spatial_scope = Some("cache-1@local".into());
            if obs.observation_conditions.is_empty() {
                obs.observation_conditions =
                    vec!["authoritative resource event log for T=0..70".into()];
            }
        }
        Ok(obs)
    }

    pub fn compare_shared_empty(&self) -> Result<ComparisonReport> {
        self.compare_shared_empty_ordered(vec![
            "H1-acquired-before-arrival".into(),
            "H2-initially-empty".into(),
        ])
    }

    pub fn compare_shared_empty_ordered(
        &self,
        hypothesis_ids: Vec<String>,
    ) -> Result<ComparisonReport> {
        let mut overrides = BTreeMap::new();
        for id in ["P-H1-empty", "P-H2-empty"] {
            overrides.insert(
                id.into(),
                self.obs_from_catalog("EV-EMPTY-T70", ObservableKind::CacheEmptyAtTime)?,
            );
        }
        for id in ["P-H1-remain", "P-H2-remain"] {
            overrides.insert(
                id.into(),
                self.obs_from_catalog("EV-EMPTY-T70", ObservableKind::ResourceRemainingQuantity)?,
            );
        }

        let mut map = BTreeMap::new();
        map.insert("P-H1-empty".into(), "EV-EMPTY-T70".into());
        map.insert("P-H2-empty".into(), "EV-EMPTY-T70".into());
        map.insert("P-H1-remain".into(), "EV-EMPTY-T70".into());
        map.insert("P-H2-remain".into(), "EV-EMPTY-T70".into());

        build_comparison_report(ComparisonInput {
            investigation_id: "INV-SYN-H-shared".into(),
            evaluation_snapshot_id: "SNAP-H-shared-empty".into(),
            hypothesis_catalog: &self.hypotheses,
            hypothesis_ids,
            evidence: &self.evidence,
            evidence_selection: self.shared_empty_selection(),
            prediction_evidence_map: map,
            observation_overrides: overrides,
            simulation_config_digests: BTreeMap::from([
                ("H1".into(), self.h1_result.config_digest.clone()),
                ("H2".into(), self.h2_result.config_digest.clone()),
            ]),
            reviewed_binding_refs: vec!["BIND-QTY".into()],
            numerical_sensitivity: vec![],
        })
    }

    pub fn compare_with_acquisition(&self) -> Result<ComparisonReport> {
        self.compare_with_acquisition_ordered(vec![
            "H1-acquired-before-arrival".into(),
            "H2-initially-empty".into(),
        ])
    }

    pub fn compare_with_acquisition_ordered(
        &self,
        hypothesis_ids: Vec<String>,
    ) -> Result<ComparisonReport> {
        // Observations derived only from the shared evidence catalog — never from
        // the hypothesis simulation currently under evaluation.
        let mut overrides = BTreeMap::new();
        for id in ["P-H1-empty", "P-H2-empty"] {
            overrides.insert(
                id.into(),
                self.obs_from_catalog("EV-EMPTY-T70", ObservableKind::CacheEmptyAtTime)?,
            );
        }
        for id in ["P-H1-remain", "P-H2-remain"] {
            overrides.insert(
                id.into(),
                self.obs_from_catalog("EV-EMPTY-T70", ObservableKind::ResourceRemainingQuantity)?,
            );
        }
        let acq =
            self.obs_from_catalog("EV-ACQ-LOG", ObservableKind::SuccessfulAllocationOccurred)?;
        overrides.insert("P-H1-alloc".into(), acq.clone());
        overrides.insert("P-H2-no-alloc".into(), acq);

        let mut map = BTreeMap::new();
        map.insert("P-H1-empty".into(), "EV-EMPTY-T70".into());
        map.insert("P-H2-empty".into(), "EV-EMPTY-T70".into());
        map.insert("P-H1-alloc".into(), "EV-ACQ-LOG".into());
        map.insert("P-H2-no-alloc".into(), "EV-ACQ-LOG".into());

        build_comparison_report(ComparisonInput {
            investigation_id: "INV-SYN-H-acq".into(),
            evaluation_snapshot_id: "SNAP-H-with-acq".into(),
            hypothesis_catalog: &self.hypotheses,
            hypothesis_ids,
            evidence: &self.evidence,
            evidence_selection: self.with_acquisition_log_selection(),
            prediction_evidence_map: map,
            observation_overrides: overrides,
            simulation_config_digests: BTreeMap::from([
                ("H1".into(), self.h1_result.config_digest.clone()),
                ("H2".into(), self.h2_result.config_digest.clone()),
            ]),
            reviewed_binding_refs: vec!["BIND-QTY".into()],
            numerical_sensitivity: clock_sensitivity_notes(&self.h1_result),
        })
    }

    /// Verify simulator outcomes match hypothesis mechanism expectations.
    pub fn assert_sim_outcomes(&self) -> Result<()> {
        let h1_init =
            extract_observation(&self.h1_result, AllowedSimOutput::ResourceInitialQuantity)?;
        let h1_alloc = extract_observation(
            &self.h1_result,
            AllowedSimOutput::SuccessfulAllocationOccurred,
        )?;
        let h1_rem =
            extract_observation(&self.h1_result, AllowedSimOutput::ResourceRemainingQuantity)?;
        assert!(
            matches!(h1_init, super::prediction_binding::ExtractedObservation::Numeric { value } if (value - 1.0).abs() < 1e-9)
        );
        assert!(matches!(
            h1_alloc,
            super::prediction_binding::ExtractedObservation::Boolean { value: true }
        ));
        assert!(
            matches!(h1_rem, super::prediction_binding::ExtractedObservation::Numeric { value } if value.abs() < 1e-9)
        );

        let h2_init =
            extract_observation(&self.h2_result, AllowedSimOutput::ResourceInitialQuantity)?;
        let h2_alloc = extract_observation(
            &self.h2_result,
            AllowedSimOutput::SuccessfulAllocationOccurred,
        )?;
        let h2_rem =
            extract_observation(&self.h2_result, AllowedSimOutput::ResourceRemainingQuantity)?;
        assert!(
            matches!(h2_init, super::prediction_binding::ExtractedObservation::Numeric { value } if value.abs() < 1e-9)
        );
        assert!(matches!(
            h2_alloc,
            super::prediction_binding::ExtractedObservation::Boolean { value: false }
        ));
        assert!(
            matches!(h2_rem, super::prediction_binding::ExtractedObservation::Numeric { value } if value.abs() < 1e-9)
        );

        // Sanity: evaluator not hardcoded — live compare sim extracts to predictions
        let ps1 = self.hypotheses.prediction_sets.get("PS-H1-v1").unwrap();
        let p_alloc = ps1.predictions.get("P-H1-alloc").unwrap();
        let mut obs = ComparisonObservation::from_extracted(
            ObservableKind::SuccessfulAllocationOccurred,
            &h1_alloc,
            Some("T=0..70".into()),
        );
        obs.spatial_scope = Some("cache-1@local".into());
        obs.resource_id = Some("cache-1".into());
        obs.observation_conditions = vec!["synthetic_fixture".into()];
        let a = compare_prediction_to_observation(p_alloc, Some(&obs))?;
        assert_eq!(a.result, CompatibilityResult::Compatible);
        let _ = AllocationOutcome::Allocated; // keep import used for docs linkage
        Ok(())
    }
}

fn clock_sensitivity_notes(result: &SimulationResult) -> Vec<NumericalSensitivityNote> {
    let mut notes = Vec::new();
    for e in &result.resource_events {
        if e.outcome == AllocationOutcome::Allocated {
            // Ideal arrival: agent starts at cache in H1 fixture → ideal≈0; scheduled is event time.
            let agent = result.agents.iter().find(|a| a.agent_id == e.agent_id);
            let (ideal, scheduled, qdelay) = if let Some(ar) = agent {
                let start = &ar.initial_state.position;
                let cache = result.resource_state.resources.first().map(|r| r.position);
                let speed = 1.0_f64; // fixture walk speed
                let ideal = cache.map(|c| {
                    let dx = c.x_m - start.x_m;
                    let dy = c.y_m - start.y_m;
                    (dx * dx + dy * dy).sqrt() / speed
                });
                let scheduled = Some(e.sim_unix_seconds);
                let qdelay = ideal.map(|i| e.sim_unix_seconds as f64 - i);
                (ideal, scheduled, qdelay)
            } else {
                (None, Some(e.sim_unix_seconds), None)
            };
            notes.push(NumericalSensitivityNote {
                prediction_id: "P-H1-alloc".into(),
                ideal_arrival: ideal,
                scheduled_arrival: scheduled,
                quantization_delay: qdelay,
                arbitration_order: Some(e.arbitration_order),
                clock_quantization_dependent: true,
                note: format!(
                    "request qty={} allocated={} at T={}; arbitration_order={}. \
                     Agent-ID arbitration and integer-second scheduling are artificial; \
                     not physical evidence of causal priority. time_step={}s.",
                    e.requested_quantity,
                    e.allocated_quantity,
                    e.sim_unix_seconds,
                    e.arbitration_order,
                    result.time_step_seconds
                ),
            });
        }
    }
    if notes.is_empty() {
        notes.push(NumericalSensitivityNote {
            prediction_id: "P-H1-alloc".into(),
            ideal_arrival: None,
            scheduled_arrival: None,
            quantization_delay: None,
            arbitration_order: None,
            clock_quantization_dependent: true,
            note:
                "Clock quantization / arbitration sensitivity flagged for allocation predictions."
                    .into(),
        });
    }
    notes
}

/// Non-executable (authored-only) electrical-failure hypothesis example.
pub fn unsupported_electrical_hypothesis() -> Result<Hypothesis> {
    Hypothesis {
        schema_version: HYPOTHESIS_SCHEMA_VERSION.into(),
        hypothesis_id: "H-ELEC-UNSUPPORTED".into(),
        description: "Fictional electrical short emptied the cache indicator.".into(),
        claimed_mechanism: "Electrical circuit failure".into(),
        mechanism_executability: MechanismExecutability::AuthoredOnly {
            reason: "Nullwake does not model electrical-circuit failures; predictions must be authored, not claimed as engine outputs.".into(),
        },
        status: HypothesisStatus::Proposed,
        assumptions: AssumptionLedger {
            required_assumptions: vec!["Electrical subsystem exists (unsupported).".into()],
            shared_parameters: vec![],
            fixed_before_evaluation: vec![],
            adjustable_parameters: vec![],
            post_hoc_modifications: vec![],
            unsupported_mechanisms: vec!["electrical_circuit_failure".into()],
            evidence_used_during_construction: vec![],
        },
        required_initial_conditions: vec![],
        uncertainty_model_refs: vec![],
        binding_refs: vec![],
        evidence_refs: vec![],
        prediction_set_ids: vec![],
        known_exclusions: vec![
            "Must not claim simulator-derived predictions for electrical mechanism.".into(),
        ],
        applicability_conditions: vec![],
        revises: None,
        revision_reason: None,
        provenance_note: Some("Demonstrates AuthoredOnly / Unsupported boundary.".into()),
        digest: None,
    }
    .with_digest()
}
