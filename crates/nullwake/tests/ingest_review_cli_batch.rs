//! End-to-end CLI integration gate for human-review promotion (Directive 046).
//!
//! Synthetic claims/actors and an isolated temporary catalog only.
//! Never touches CASE-001 historical catalogs.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nullwake_sim::evidence::epistemic::EpistemicClass;
use nullwake_sim::evidence::ingest::{
    stage_candidate_claim, validate_ingest_catalog, CandidateClaim, ExtractionMethod,
    IngestCatalog, ReviewAttestationLevel, ReviewState, CANDIDATE_CLAIM_SCHEMA_VERSION,
};
use nullwake_sim::evidence::unknown::FieldPresence;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_nullwake"))
}

fn cli(args: &[&str]) -> std::process::Output {
    Command::new(bin())
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("spawn {:?}: {e}", args))
}

fn record_review(
    catalog: &Path,
    subject_id: &str,
    event_id: &str,
    reason: &str,
    actor: &str,
) -> std::process::Output {
    cli(&[
        "ingest",
        "record-review",
        "--catalog",
        catalog.to_str().unwrap(),
        "--output",
        catalog.to_str().unwrap(),
        "--subject-kind",
        "candidate_claim",
        "--subject-id",
        subject_id,
        "--from",
        "claim_pending_review",
        "--to",
        "reviewed_with_limitations",
        "--reason",
        reason,
        "--actor",
        actor,
        "--human",
        "--event-id",
        event_id,
    ])
}

fn build_eight_assisted_pending(tmp: &Path) -> (PathBuf, Vec<String>) {
    let store = tmp.join("store");
    fs::create_dir_all(&store).unwrap();
    let base = nullwake_sim::evidence::ingest::case_syn_ingest_001(&store).unwrap();
    let art = base.artifacts.values().next().unwrap().artifact_id.clone();
    let loc = base.locators.keys().next().unwrap().clone();

    let mut cat = IngestCatalog::new("CASE-SYN-CLI-D046");
    cat.title = Some("Directive 046 CLI batch fixture".into());
    cat.artifacts = base.artifacts.clone();
    cat.acquisitions = base.acquisitions.clone();
    cat.locators = base.locators.clone();
    cat.transcriptions = base.transcriptions.clone();
    cat.translations = base.translations.clone();
    cat.edges = base.edges.clone();
    cat.trust_root = None;

    let mut subjects = Vec::new();
    for i in 1..=8 {
        let id = format!("CC-SYN-CLI-{i:02}");
        subjects.push(id.clone());
        let claim = stage_candidate_claim(CandidateClaim {
            schema_version: CANDIDATE_CLAIM_SCHEMA_VERSION.into(),
            claim_id: id,
            artifact_id: art.clone(),
            locator_id: loc.clone(),
            original_language_span: Some(format!("synthetic span {i}")),
            transcription_id: None,
            translation_id: None,
            subject: format!("synthetic.cli.{i}"),
            predicate: "records".into(),
            object_or_value: format!("value-{i}"),
            units: None,
            time_qualifier: FieldPresence::Unknown { notes: None },
            location_qualifier: FieldPresence::Unknown { notes: None },
            epistemic_class: EpistemicClass::Unknown,
            extraction_method: ExtractionMethod::Assisted,
            extraction_uncertainty: vec!["synthetic CLI batch only".into()],
            review_status: ReviewState::ClaimPendingReview,
            provenance_notes: vec![],
            stable_claim_id: None,
            revises: None,
            revision_reason: None,
            digest: None,
        })
        .unwrap();
        cat.insert_candidate_claim(claim).unwrap();
    }

    // Superseded prior revision (wrong-revision negative case).
    let old = stage_candidate_claim(CandidateClaim {
        schema_version: CANDIDATE_CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CC-SYN-CLI-OLD-REV".into(),
        artifact_id: art.clone(),
        locator_id: loc.clone(),
        original_language_span: None,
        transcription_id: None,
        translation_id: None,
        subject: "synthetic.cli.old".into(),
        predicate: "records".into(),
        object_or_value: "old".into(),
        units: None,
        time_qualifier: FieldPresence::Unknown { notes: None },
        location_qualifier: FieldPresence::Unknown { notes: None },
        epistemic_class: EpistemicClass::Unknown,
        extraction_method: ExtractionMethod::Assisted,
        extraction_uncertainty: vec![],
        review_status: ReviewState::ClaimPendingReview,
        provenance_notes: vec![],
        stable_claim_id: Some("stable.cli.rev".into()),
        revises: None,
        revision_reason: None,
        digest: None,
    })
    .unwrap();
    cat.insert_candidate_claim(old).unwrap();
    let mut old = cat.candidate_claims["CC-SYN-CLI-OLD-REV"].clone();
    old.review_status = ReviewState::Superseded;
    old.digest = None;
    cat.candidate_claims
        .insert(old.claim_id.clone(), old.with_digest().unwrap());

    let active = stage_candidate_claim(CandidateClaim {
        schema_version: CANDIDATE_CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CC-SYN-CLI-NEW-REV".into(),
        artifact_id: art,
        locator_id: loc,
        original_language_span: None,
        transcription_id: None,
        translation_id: None,
        subject: "synthetic.cli.new".into(),
        predicate: "records".into(),
        object_or_value: "new".into(),
        units: None,
        time_qualifier: FieldPresence::Unknown { notes: None },
        location_qualifier: FieldPresence::Unknown { notes: None },
        epistemic_class: EpistemicClass::Unknown,
        extraction_method: ExtractionMethod::Assisted,
        extraction_uncertainty: vec![],
        review_status: ReviewState::ClaimPendingReview,
        provenance_notes: vec![],
        stable_claim_id: Some("stable.cli.rev".into()),
        revises: Some("CC-SYN-CLI-OLD-REV".into()),
        revision_reason: Some("synthetic revision".into()),
        digest: None,
    })
    .unwrap();
    cat.insert_candidate_claim(active).unwrap();

    let cat = cat.with_digest().unwrap();
    let catalog_path = tmp.join("work_catalog.json");
    cat.write_json(&catalog_path).unwrap();
    (catalog_path, subjects)
}

#[test]
fn exp078_cli_review_batch_interrupt_resume_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let (catalog_path, subjects) = build_eight_assisted_pending(tmp.path());
    let actor = "FICTIONAL-CLI-REVIEWER-D046";

    let loaded = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(loaded.review_events.len(), 0);
    assert_eq!(
        subjects
            .iter()
            .filter(|id| matches!(
                loaded.candidate_claims[*id].review_status,
                ReviewState::ClaimPendingReview
            ))
            .count(),
        8
    );
    assert!(loaded.trust_root.is_none());

    // Phase 1: three accepts, then interrupt.
    for i in 1..=3 {
        let out = record_review(
            &catalog_path,
            &subjects[i - 1],
            &format!("REV-SYN-CLI-{i:02}"),
            &format!("FICTIONAL accept-with-limitations #{i}"),
            actor,
        );
        assert!(
            out.status.success(),
            "record {i} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let mid = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(mid.review_events.len(), 3);
    assert_eq!(
        mid.candidate_claims
            .values()
            .filter(|c| subjects.contains(&c.claim_id)
                && matches!(c.review_status, ReviewState::ReviewedWithLimitations))
            .count(),
        3
    );
    assert_eq!(
        mid.candidate_claims
            .values()
            .filter(|c| subjects.contains(&c.claim_id)
                && matches!(c.review_status, ReviewState::ClaimPendingReview))
            .count(),
        5
    );

    // Phase 2: reload + reconcile (projections already synced by CLI).
    let mut resumed = IngestCatalog::load_json(&catalog_path).unwrap();
    let reconciled = resumed
        .reconcile_candidate_claim_review_projections()
        .unwrap();
    assert!(reconciled.is_empty());
    resumed = resumed.with_digest().unwrap();
    resumed.write_json(&catalog_path).unwrap();

    // Phase 3: resume remaining five.
    for i in 4..=8 {
        let out = record_review(
            &catalog_path,
            &subjects[i - 1],
            &format!("REV-SYN-CLI-{i:02}"),
            &format!("FICTIONAL accept-with-limitations #{i}"),
            actor,
        );
        assert!(
            out.status.success(),
            "resume record {i} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let done = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(done.review_events.len(), 8);
    let unique: BTreeSet<_> = done
        .review_events
        .iter()
        .map(|e| e.event_id.clone())
        .collect();
    assert_eq!(unique.len(), 8);
    assert_eq!(
        subjects
            .iter()
            .filter(|id| matches!(
                done.candidate_claims[*id].review_status,
                ReviewState::ReviewedWithLimitations
            ))
            .count(),
        8
    );
    for ev in &done.review_events {
        assert!(ev.human_reviewer);
        assert_eq!(
            ev.attestation_level,
            ReviewAttestationLevel::RecordedAttested
        );
        assert_ne!(ev.attestation_level, ReviewAttestationLevel::Authenticated);
        assert_eq!(ev.actor_label.as_deref(), Some(actor));
    }

    let report = validate_ingest_catalog(&done).unwrap();
    assert!(report.ok, "{:?}", report.errors);

    let d1 = done.offline_rebuild_digest().unwrap();
    let reload = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(reload.offline_rebuild_digest().unwrap(), d1);

    let cat_s = catalog_path.to_str().unwrap();
    let validate = cli(&["ingest", "validate", "--catalog", cat_s]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );
    let rebuild = cli(&["ingest", "rebuild", "--catalog", cat_s]);
    assert!(
        rebuild.status.success(),
        "{}",
        String::from_utf8_lossy(&rebuild.stderr)
    );
    let queue = cli(&[
        "ingest",
        "review-queue",
        "--catalog",
        cat_s,
        "--historical-active",
    ]);
    assert!(
        queue.status.success(),
        "{}",
        String::from_utf8_lossy(&queue.stderr)
    );
    let queue_out = String::from_utf8_lossy(&queue.stdout);
    // Synthetic acquisitions are not historical-active; batch claims must not be pending.
    assert!(!queue_out.contains("CC-SYN-CLI-0"));

    // Phase 4: identical re-run — no duplicate events / digest stable.
    for i in 1..=8 {
        let out = record_review(
            &catalog_path,
            &subjects[i - 1],
            &format!("REV-SYN-CLI-{i:02}"),
            &format!("FICTIONAL accept-with-limitations #{i}"),
            actor,
        );
        assert!(
            out.status.success(),
            "idempotent re-record {i} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let again = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(again.review_events.len(), 8);
    assert_eq!(again.offline_rebuild_digest().unwrap(), d1);

    let digest_before = again.compute_digest().unwrap();

    // Invalid actor (whitespace) must fail without mutating prior records.
    let bad_actor = cli(&[
        "ingest",
        "record-review",
        "--catalog",
        cat_s,
        "--output",
        cat_s,
        "--subject-kind",
        "candidate_claim",
        "--subject-id",
        "CC-SYN-CLI-01",
        "--from",
        "claim_pending_review",
        "--to",
        "reviewed_with_limitations",
        "--reason",
        "should fail",
        "--actor",
        "   ",
        "--human",
        "--event-id",
        "REV-SYN-CLI-BAD-ACTOR",
    ]);
    assert!(!bad_actor.status.success());

    // Wrong claim / revision id.
    let wrong = record_review(
        &catalog_path,
        "CC-SYN-CLI-DOES-NOT-EXIST",
        "REV-SYN-CLI-WRONG",
        "wrong subject",
        actor,
    );
    assert!(!wrong.status.success());

    // Superseded revision cannot be promoted as pending.
    let wrong_rev = record_review(
        &catalog_path,
        "CC-SYN-CLI-OLD-REV",
        "REV-SYN-CLI-OLD-REV",
        "wrong revision",
        actor,
    );
    assert!(!wrong_rev.status.success());

    // Conflicting event: claim already reviewed_with_limitations.
    let conflict = record_review(
        &catalog_path,
        "CC-SYN-CLI-01",
        "REV-SYN-CLI-CONFLICT",
        "conflict from pending again",
        actor,
    );
    assert!(!conflict.status.success());

    let after_fail = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(after_fail.review_events.len(), 8);
    assert_eq!(after_fail.compute_digest().unwrap(), digest_before);
}

#[test]
fn exp079_cli_never_authenticates_without_trust_root() {
    let tmp = tempfile::tempdir().unwrap();
    let (catalog_path, subjects) = build_eight_assisted_pending(tmp.path());
    let out = record_review(
        &catalog_path,
        &subjects[0],
        "REV-SYN-CLI-AUTH",
        "FICTIONAL auth ceiling check",
        "FICTIONAL-CLI-REVIEWER-D046",
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let loaded = IngestCatalog::load_json(&catalog_path).unwrap();
    let ev = loaded
        .review_events
        .iter()
        .find(|e| e.event_id == "REV-SYN-CLI-AUTH")
        .unwrap();
    assert_eq!(
        ev.attestation_level,
        ReviewAttestationLevel::RecordedAttested
    );
    assert!(loaded.trust_root.is_none());
}

fn build_twelve_assisted_pending(tmp: &Path) -> (PathBuf, Vec<String>) {
    let store = tmp.join("store12");
    fs::create_dir_all(&store).unwrap();
    let base = nullwake_sim::evidence::ingest::case_syn_ingest_001(&store).unwrap();
    let art = base.artifacts.values().next().unwrap().artifact_id.clone();
    let loc = base.locators.keys().next().unwrap().clone();

    let mut cat = IngestCatalog::new("CASE-SYN-CLI-D054");
    cat.title = Some("Directive 054 CLI batch fixture (12 claims)".into());
    cat.artifacts = base.artifacts.clone();
    cat.acquisitions = base.acquisitions.clone();
    cat.locators = base.locators.clone();
    cat.transcriptions = base.transcriptions.clone();
    cat.translations = base.translations.clone();
    cat.edges = base.edges.clone();
    cat.trust_root = None;

    let mut subjects = Vec::new();
    for i in 1..=12 {
        let id = format!("CC-SYN-D054-{i:02}");
        subjects.push(id.clone());
        let claim = stage_candidate_claim(CandidateClaim {
            schema_version: CANDIDATE_CLAIM_SCHEMA_VERSION.into(),
            claim_id: id,
            artifact_id: art.clone(),
            locator_id: loc.clone(),
            original_language_span: Some(format!("synthetic D054 span {i}")),
            transcription_id: None,
            translation_id: None,
            subject: format!("synthetic.d054.{i}"),
            predicate: "records".into(),
            object_or_value: format!("value-{i}"),
            units: None,
            time_qualifier: FieldPresence::Unknown { notes: None },
            location_qualifier: FieldPresence::Unknown { notes: None },
            epistemic_class: EpistemicClass::Unknown,
            extraction_method: ExtractionMethod::Assisted,
            extraction_uncertainty: vec!["synthetic D054 CLI batch only".into()],
            review_status: ReviewState::ClaimPendingReview,
            provenance_notes: vec![],
            stable_claim_id: None,
            revises: None,
            revision_reason: None,
            digest: None,
        })
        .unwrap();
        cat.insert_candidate_claim(claim).unwrap();
    }

    let cat = cat.with_digest().unwrap();
    let catalog_path = tmp.join("work_catalog_d054.json");
    cat.write_json(&catalog_path).unwrap();
    (catalog_path, subjects)
}

/// Synthetic twelve-claim batch: interrupt, resume, idempotent re-run, fail-safe negatives.
/// Isolated temporary catalog only — never touches CASE-001 / D051.
#[test]
fn exp082_cli_d054_style_twelve_claim_interrupt_resume_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let (catalog_path, subjects) = build_twelve_assisted_pending(tmp.path());
    let actor = "FICTIONAL-CLI-REVIEWER-D054";

    let loaded = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(loaded.review_events.len(), 0);
    assert_eq!(subjects.len(), 12);
    assert!(loaded.trust_root.is_none());

    // Phase 1: five accepts, then interrupt.
    for i in 1..=5 {
        let out = record_review(
            &catalog_path,
            &subjects[i - 1],
            &format!("REV-SYN-D054-{i:03}"),
            &format!("FICTIONAL D054 accept-with-limitations #{i}"),
            actor,
        );
        assert!(
            out.status.success(),
            "record {i} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let mid = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(mid.review_events.len(), 5);
    assert_eq!(
        mid.candidate_claims
            .values()
            .filter(|c| subjects.contains(&c.claim_id)
                && matches!(c.review_status, ReviewState::ReviewedWithLimitations))
            .count(),
        5
    );
    assert_eq!(
        mid.candidate_claims
            .values()
            .filter(|c| subjects.contains(&c.claim_id)
                && matches!(c.review_status, ReviewState::ClaimPendingReview))
            .count(),
        7
    );

    // Phase 2: reload + reconcile (projections already synced by CLI).
    let mut resumed = IngestCatalog::load_json(&catalog_path).unwrap();
    let reconciled = resumed
        .reconcile_candidate_claim_review_projections()
        .unwrap();
    assert!(reconciled.is_empty());
    resumed = resumed.with_digest().unwrap();
    resumed.write_json(&catalog_path).unwrap();

    // Phase 3: resume remaining seven → exactly twelve events.
    for i in 6..=12 {
        let out = record_review(
            &catalog_path,
            &subjects[i - 1],
            &format!("REV-SYN-D054-{i:03}"),
            &format!("FICTIONAL D054 accept-with-limitations #{i}"),
            actor,
        );
        assert!(
            out.status.success(),
            "resume record {i} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let done = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(done.review_events.len(), 12);
    let unique: BTreeSet<_> = done
        .review_events
        .iter()
        .map(|e| e.event_id.clone())
        .collect();
    assert_eq!(unique.len(), 12);
    assert_eq!(
        subjects
            .iter()
            .filter(|id| matches!(
                done.candidate_claims[*id].review_status,
                ReviewState::ReviewedWithLimitations
            ))
            .count(),
        12
    );
    for ev in &done.review_events {
        assert!(ev.human_reviewer);
        assert_eq!(
            ev.attestation_level,
            ReviewAttestationLevel::RecordedAttested
        );
        assert_ne!(ev.attestation_level, ReviewAttestationLevel::Authenticated);
        assert_eq!(ev.actor_label.as_deref(), Some(actor));
        assert!(ev.event_id.starts_with("REV-SYN-D054-"));
    }

    let report = validate_ingest_catalog(&done).unwrap();
    assert!(report.ok, "{:?}", report.errors);

    let d1 = done.offline_rebuild_digest().unwrap();
    let reload = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(reload.offline_rebuild_digest().unwrap(), d1);

    let cat_s = catalog_path.to_str().unwrap();
    let validate = cli(&["ingest", "validate", "--catalog", cat_s]);
    assert!(
        validate.status.success(),
        "{}",
        String::from_utf8_lossy(&validate.stderr)
    );
    let rebuild = cli(&["ingest", "rebuild", "--catalog", cat_s]);
    assert!(
        rebuild.status.success(),
        "{}",
        String::from_utf8_lossy(&rebuild.stderr)
    );

    // Phase 4: identical re-run — no duplicate events / digest stable.
    for i in 1..=12 {
        let out = record_review(
            &catalog_path,
            &subjects[i - 1],
            &format!("REV-SYN-D054-{i:03}"),
            &format!("FICTIONAL D054 accept-with-limitations #{i}"),
            actor,
        );
        assert!(
            out.status.success(),
            "idempotent re-record {i} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let again = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(again.review_events.len(), 12);
    assert_eq!(again.offline_rebuild_digest().unwrap(), d1);

    let digest_before = again.compute_digest().unwrap();

    // Wrong claim id.
    let wrong = record_review(
        &catalog_path,
        "CC-SYN-D054-DOES-NOT-EXIST",
        "REV-SYN-D054-WRONG",
        "wrong subject",
        actor,
    );
    assert!(!wrong.status.success());

    // Conflicting event: claim already reviewed_with_limitations.
    let conflict = record_review(
        &catalog_path,
        &subjects[0],
        "REV-SYN-D054-CONFLICT",
        "conflict from pending again",
        actor,
    );
    assert!(!conflict.status.success());

    let after_fail = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(after_fail.review_events.len(), 12);
    assert_eq!(after_fail.compute_digest().unwrap(), digest_before);
}

/// D061-style 11-claim batch on synthetic copy: interrupt after 5, resume, reject duplicates/conflicts.
#[test]
fn exp084_cli_d061_style_eleven_claim_interrupt_resume_idempotent() {
    let tmp_dir = tempfile::tempdir().unwrap();
    let tmp = tmp_dir.path();
    let store = tmp.join("store");
    let mut cat = nullwake_sim::evidence::ingest::case_syn_ingest_001(&store).unwrap();
    cat.trust_root = None;

    let base_art = cat.artifacts.values().next().unwrap().artifact_id.clone();
    let base_loc = cat.locators.values().next().unwrap().locator_id.clone();
    let base_tx = cat
        .transcriptions
        .values()
        .next()
        .unwrap()
        .transcription_id
        .clone();
    let base_tr = cat
        .translations
        .values()
        .next()
        .unwrap()
        .translation_id
        .clone();

    let mut subjects = Vec::new();
    for i in 1..=11usize {
        let cid = format!("CC-SYN-D061-{i:03}");
        let claim = stage_candidate_claim(CandidateClaim {
            schema_version: CANDIDATE_CLAIM_SCHEMA_VERSION.into(),
            claim_id: cid.clone(),
            artifact_id: base_art.clone(),
            locator_id: base_loc.clone(),
            original_language_span: Some(format!("synthetic medical span {i}")),
            transcription_id: Some(base_tx.clone()),
            translation_id: Some(base_tr.clone()),
            subject: format!("synthetic.d061.{i}"),
            predicate: "records_medical_finding".into(),
            object_or_value: format!("value_{i}"),
            units: None,
            time_qualifier: FieldPresence::Unknown {
                notes: Some("synthetic".into()),
            },
            location_qualifier: FieldPresence::Unknown {
                notes: Some("synthetic".into()),
            },
            epistemic_class: EpistemicClass::DirectRecordedObservation,
            extraction_method: ExtractionMethod::Assisted,
            extraction_uncertainty: vec!["synthetic test only".into()],
            review_status: ReviewState::ClaimPendingReview,
            provenance_notes: vec!["synthetic d061 batch".into()],
            stable_claim_id: None,
            revises: None,
            revision_reason: None,
            digest: None,
        })
        .unwrap();
        cat.insert_candidate_claim(claim).unwrap();
        subjects.push(cid);
    }
    let base_events = cat.review_events.len();
    let cat = cat.with_digest().unwrap();
    let catalog_path = tmp.join("work_catalog_d061.json");
    cat.write_json(&catalog_path).unwrap();

    let actor = "FICTIONAL_REVIEWER_SYNTHETIC_D061";

    // Phase 1: record first 5, simulate interruption.
    for (idx, cid) in subjects.iter().take(5).enumerate() {
        let ev = format!("REV-SYN-D061-{:03}", idx + 1);
        let out = record_review(&catalog_path, cid, &ev, &format!("limitation {idx}"), actor);
        assert!(
            out.status.success(),
            "phase1 {ev}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let mid = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(mid.review_events.len(), base_events + 5);

    // Phase 2: resume from catalog review_events, skip existing 1..=5, record 6..=11.
    for (idx, cid) in subjects.iter().enumerate() {
        let ev = format!("REV-SYN-D061-{:03}", idx + 1);
        let cur = IngestCatalog::load_json(&catalog_path).unwrap();
        if cur.review_events.iter().any(|e| e.event_id == ev) {
            assert!(matches!(
                cur.candidate_claims.get(cid).unwrap().review_status,
                ReviewState::ReviewedWithLimitations
            ));
            continue;
        }
        let out = record_review(&catalog_path, cid, &ev, &format!("limitation {idx}"), actor);
        assert!(
            out.status.success(),
            "phase2 {ev}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let done = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(done.review_events.len(), base_events + 11);
    let syn_events: Vec<_> = done
        .review_events
        .iter()
        .filter(|e| e.event_id.starts_with("REV-SYN-D061-"))
        .collect();
    assert_eq!(syn_events.len(), 11);
    for (idx, cid) in subjects.iter().enumerate() {
        let c = done.candidate_claims.get(cid).unwrap();
        assert!(matches!(
            c.review_status,
            ReviewState::ReviewedWithLimitations
        ));
        assert_eq!(c.artifact_id, base_art);
        assert_eq!(c.locator_id, base_loc);
        assert_eq!(c.transcription_id.as_deref(), Some(base_tx.as_str()));
        assert_eq!(c.translation_id.as_deref(), Some(base_tr.as_str()));
        let ev = syn_events[idx];
        assert!(ev.human_reviewer);
        assert_eq!(
            ev.attestation_level,
            ReviewAttestationLevel::RecordedAttested
        );
    }
    // TX and TR remain pending review (not silently promoted).
    assert!(matches!(
        done.transcriptions.get(&base_tx).unwrap().review_status,
        ReviewState::TranscriptionPendingReview
    ));
    assert!(matches!(
        done.translations.get(&base_tr).unwrap().review_status,
        ReviewState::TranslationPendingReview
    ));

    let digest_before = done.compute_digest().unwrap();

    // Duplicate event ID rejected.
    let dup = record_review(
        &catalog_path,
        &subjects[0],
        "REV-SYN-D061-001",
        "duplicate",
        actor,
    );
    assert!(!dup.status.success());

    // Conflicting transition rejected.
    let conflict = record_review(
        &catalog_path,
        &subjects[0],
        "REV-SYN-D061-CONFLICT",
        "conflict",
        actor,
    );
    assert!(!conflict.status.success());

    let after_fail = IngestCatalog::load_json(&catalog_path).unwrap();
    assert_eq!(after_fail.review_events.len(), base_events + 11);
    assert_eq!(after_fail.compute_digest().unwrap(), digest_before);
}
