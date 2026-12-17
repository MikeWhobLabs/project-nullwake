# M7D: Held-Out Validation and Reproducible Reporting

**Status:** Complete (uncommitted pending review; do not implement M8 or commit/push without authorization)  
**Predecessor Commit (M7C):** `1cf86abafe68a6fff744bbf1ed6b1facf178ccf0` (`feat(nullwake): add hypothesis registration and statistical baselines (M7C)`)  
**Scope:** Domain-neutral dataset partitioning, locked held-out evaluation bindings, standalone reproducibility manifests, independent re-execution verification, 7-section auditable reports, and additive non-interactive CLI commands.

---

## 1. Implementation Summary

M7D completes the multi-case research foundation before any mechanical text-generation work begins in M8:

1. **M7C Finalization:** Verified 571/571 workspace tests passing, verified all 6 protected CASE-001 hashes/timestamps unchanged, verified `nullwake-research` and `nullwake-voynich` isolation from `nullwake-sim`, and committed only the 16 M7C files cleanly at commit `1cf86abafe68a6fff744bbf1ed6b1facf178ccf0` (all 8 pre-existing untracked CASE-001 review artifacts left untouched).
2. **Domain-Neutral Partitioning & Manifests (`nullwake-research`):**
   - Added [`crates/nullwake-research/src/partition.rs`](../../crates/nullwake-research/src/partition.rs) (`PartitionManifest`, `PartitionRole`, `PartitionGroupingRule`, `PartitionItem`).
   - Extended [`crates/nullwake-research/src/locked_experiment.rs`](../../crates/nullwake-research/src/locked_experiment.rs) backward-compatibly with optional `partition_id`, `partition_manifest_digest`, `evaluation_mode` (`Exploratory` vs. `ConfirmatoryHeldOut`), and `random_seed`, preserving `exp-m7c-baseline-v1` digest `6471a039e5460e3aef56732eed5ff1ecbfaa1b1c1796d4f8a5f5453347ec4f22` untouched.
   - Added [`crates/nullwake-research/src/manifest_repro.rs`](../../crates/nullwake-research/src/manifest_repro.rs) (`ExperimentReproducibilityManifest`, `VolatileExecutionInfo`).
3. **Held-Out Execution & Independent Re-Execution Verification (`nullwake-voynich`):**
   - Refactored shared preflight checks and corpus scope helpers cleanly inside [`crates/nullwake-voynich/src/baseline.rs`](../../crates/nullwake-voynich/src/baseline.rs) to avoid duplicating baseline logic.
   - Added [`crates/nullwake-voynich/src/held_out.rs`](../../crates/nullwake-voynich/src/held_out.rs) implementing `validate_partition_against_corpus`, `run_held_out_experiment`, the 7-section `HeldOutEvaluationReport` (defaulting to `OutcomeClassification::InsufficientEvidence`), and `verify_held_out_bundle`.
4. **CASE-002 Artifacts & Non-Interactive CLI (`nullwake`):**
   - Added `create-partition`, `validate-partition`, `run-held-out`, `verify-report`, and `inspect-manifest` subcommands under `nullwake voynich` in [`crates/nullwake/src/main.rs`](../../crates/nullwake/src/main.rs) with zero interactive prompts.
   - Generated [`cases/CASE-002-VOYNICH/partitions/part_m7d_6f_section_v1.json`](../../cases/CASE-002-VOYNICH/partitions/part_m7d_6f_section_v1.json) and [`cases/CASE-002-VOYNICH/experiments/exp_m7d_heldout_v1.locked.json`](../../cases/CASE-002-VOYNICH/experiments/exp_m7d_heldout_v1.locked.json), and updated [`cases/CASE-002-VOYNICH/case_manifest.json`](../../cases/CASE-002-VOYNICH/case_manifest.json) (`manifest_digest = 8e876dd40ce3c378b6240287625fd21d0a9a7385efee13cf744b6206640e7d4a`, `status = "proposed"`).

---

## 2. Partitioning Model

Dataset splits are represented explicitly in `PartitionManifest`:

- **Roles (`PartitionRole`):** `development`, `validation`, and `held_out` (both `development` and `held_out` required non-empty).
- **Disjointness & Cross-Witness Leakage Guard:**
  - Assignment operates strictly on canonical `unit_id` (Voynich `FolioId`) rather than witness-qualified strings. Witness-prefixed identifiers such as `W-VT0E:f1v` are rejected during segment and partition validation, preventing the same folio from appearing in `development` under one witness and `held_out` under another.
  - Any `unit_id` assigned within the same role twice or across multiple roles fails `PartitionManifest::validate()`.
- **Grouping Rules (`PartitionGroupingRule`):**
  - `folio_level`: enforces per-folio disjointness across all roles and witnesses.
  - `section_level`: additionally enforces that every `group_key` (verified against catalog `FolioMetadata.section` in `validate_partition_against_corpus`) belongs to at most one `PartitionRole`.
- **CASE-002 Partition (`part-m7d-6f-section-v1`, `section_level`):**
  - `development` (`herbal`): `f1v`, `f2r`, `f2v`
  - `validation` (`text_only`): `f1r`, `f76r`
  - `held_out` (`biological`): `f75r`
  - `partition_digest`: `57b44952aed8009f453bb6348d689f18b92a637e82ff58df0dcdb850e6bd8e8c`

---

## 3. Reproducibility Manifest Format

`ExperimentReproducibilityManifest` separates deterministic identity fields from volatile runtime metadata:

- **Deterministic Fields Covered by `deterministic_digest` (float-free canonical JSON SHA-256 via `CanonicalManifestDigestView`):**
  - `schema_version`, `case_id`, `experiment_id`
  - `experiment_lock_digest`, `hypothesis_registry_digest`, `corpus_catalog_digest`
  - `partition_id`, `partition_manifest_digest`
  - `input_source_digests` (`BTreeMap` of every source/witness raw SHA-256)
  - `normalization_profile_digests` (`BTreeMap` of every locked profile SHA-256)
  - `implementation_version`, `random_seed`
  - `output_artifact_digests` (`"held_out_report"` SHA-256)
  - `known_limitations`
- **Volatile Fields Excluded from `deterministic_digest` (`VolatileExecutionInfo`):**
  - `executed_at_utc`, `os`, `arch`, `host_label`, `git_commit`, `tool_command`
  - Changing any combination of timestamps, OS, host labels, or commit markers produces an identical `deterministic_digest`.

---

## 4. Verification Procedure

Independent verification (`verify_held_out_bundle` / `nullwake voynich verify-report`) refuses to trust self-reported embedded hashes alone and performs full re-execution:

1. Verifies stored `HeldOutEvaluationReport::verify_digest()` and `ExperimentReproducibilityManifest::verify_deterministic_digest()`.
2. Loads the locked `LockedExperimentDefinition`, `PartitionManifest`, `VoynichCorpusCatalog`, and `HypothesisRegistry`.
3. Executes `run_held_out_experiment` from raw witness bytes on disk:
   - Verifies experiment is `PredictionsLocked` and matches `verify_lock_digest()`.
   - Verifies raw witness file SHA-256 digests against `corpus_catalog.json`.
   - Verifies normalization profile digests and `partition_manifest_digest`.
   - Subsets normalized documents strictly to each partition role and recomputes all baseline statistics, cross-witness comparisons, 7-section report payload, `report_digest`, and `manifest.deterministic_digest`.
4. Compares recomputed `experiment_id`, `experiment_lock_digest`, `partition_digest`, full `HeldOutEvaluationReport` equality + `report_digest`, `input_source_digests`, `normalization_profile_digests`, and `output_artifact_digests` + `manifest.deterministic_digest` against the stored bundle, ignoring `volatile_metadata`. Any discrepancy returns an explicit error (`IntegrityMismatch` / `Validation`).

---

## 5. Demonstrated Negative Tests

All 7 mandatory failure modes plus forged self-consistent re-hashing are covered in [`crates/nullwake-voynich/tests/m7d_held_out_verification.rs`](../../crates/nullwake-voynich/tests/m7d_held_out_verification.rs) (running strictly on isolated `TempDir` copies):

| # | Test Case | Tampered Condition | Result |
|---|-----------|--------------------|--------|
| 1 | `negative_1_input_bytes_tampered_fails_verification` | Appended byte to `sources/raw/ZL3b-n_excerpt_m7b.ivtff.txt` | Rejected (`Validation("corpus integrity check failed...")`) |
| 2 | `negative_2_partition_membership_changed_fails_verification` | Moved `f76r` to `held_out` and recomputed `partition_digest` | Rejected (`IntegrityMismatch` on `partition_manifest_digest`) |
| 3 | `negative_3_experiment_parameters_changed_fails_verification` | Modified `ngram_orders` (both un-rehashed and cleanly re-locked `v2`) | Rejected (`IntegrityMismatch`) |
| 4 | `negative_4_normalization_profile_changed_fails_verification` | Mutated `norm-eva-conservative-v1` description in catalog | Rejected (`IntegrityMismatch` on profile digest) |
| 5 | `negative_5_witness_substituted_fails_verification` | Replaced `IT2a-n_excerpt_m7b.ivtff.txt` bytes with `ZL3b-n` bytes | Rejected (`Validation("corpus integrity check failed...")`) |
| 6 | `negative_6_output_tampered_and_self_consistent_forgery_both_fail_verification` | (A) Flipped `outcome_classification` without re-hashing; (B) Flipped `outcome_classification` AND recomputed `report_digest`, updated `output_artifact_digests`, and recomputed `deterministic_digest` | Both (A) and self-consistent forgery (B) rejected (`IntegrityMismatch`) via full re-execution |
| 7 | `negative_7_corrupted_lock_digest_fails_verification` | Replaced `spec.lock_digest` with `"ffff...ffff"` | Rejected (`IntegrityMismatch` in `nullwake-research`) |

Additional M7D structural guards in [`crates/nullwake-research/tests/m7d_partitions_and_manifests.rs`](../../crates/nullwake-research/tests/m7d_partitions_and_manifests.rs) and [`crates/nullwake/tests/voynich_cli_m7d.rs`](../../crates/nullwake/tests/voynich_cli_m7d.rs) verify folio disjointness, `W-VT0E:f1v` leakage rejection, `section_level` group isolation, `ConfirmatoryHeldOut` binding enforcement, backward compatibility with M7C locks, and CLI tamper rejection.

---

## 6. Sample Reports

Executed non-interactively via CLI (`nullwake voynich run-held-out` & `nullwake voynich verify-report`) against `exp-m7d-heldout-v1` (`lock_digest = 5924924f3bd350833d996b611ab54ede99bff393a1d5c299d563996e258f927e`) and `part-m7d-6f-section-v1`:

- **Report Digest (`report_digest`):** `1963badc816d680a5c0b15fcf41fc1cfb716ee4eee9e3d33c402f8cfa14dc241`
- **Manifest Deterministic Digest (`deterministic_digest`):** `37be8edadb65a093688fd7fe67d6a01c0ee3e9cc790f8f3e476e4b73c0a9ba1e`
- **Outcome Classification:** `insufficient_evidence` (`is_validation_fixture_only = true`)
- **Partition Overlap Check:** `dev_val = 0`, `dev_held_out = 0`, `val_held_out = 0`, `cross_role_shared_sections = 0`, `cross_witness_folio_leakage_detected = false`
- **Per-Partition Totals (across 7 `witness@profile` runs per role):**
  - `development` (`herbal`: `f1v, f2r, f2v` — 3 folios): `220` lines, `1700` confirmed tokens, `33` excluded tokens
  - `validation` (`text_only`: `f1r, f76r` — 2 folios): `588` lines, `5191` confirmed tokens, `143` excluded tokens
  - `held_out` (`biological`: `f75r` — 1 folio): `364` lines, `2840` confirmed tokens, `48` excluded tokens
- **Selected Held-Out (`f75r`) Direct Observation Breakdown:**
  - `W-ZL3B@norm-eva-conservative-v1`: `358` confirmed tokens, `32` uncertainty-excluded tokens
  - `W-ZL3B@norm-eva-split-uncertain-space-v1`: `413` confirmed tokens (demonstrating sensitivity to uncertain word boundaries `,`)
  - `W-CD2A@norm-currier-conservative-v1`: `381` confirmed tokens (Currier alphabet kept distinct from EVA)
- **7 Auditable Report Sections Populated:** `direct_observations`, `normalization_dependent_measurements`, `interpretation_dependent_measurements`, `hypothesis_predictions` (3 registered hypotheses with `not_yet_specified` predictions), `evaluation_results`, `corpus_scope_and_limitations` + `known_limitations`, and `unsupported_conclusions`.

---

## 7. Test Results

### Full Workspace Verification (Run #1 & Run #2 Consecutive)

Both runs executed `cargo test --workspace` back-to-back with **588 passed, 0 failed, 0 ignored**:

| Crate | Target | Run #1 | Run #2 |
|-------|--------|--------|--------|
| `nullwake` | `src/main.rs` | 0 passed | 0 passed |
| `nullwake` | `tests/case_cli_m7a.rs` | 3 passed | 3 passed |
| `nullwake` | `tests/ingest_review_cli_batch.rs` | 7 passed | 7 passed |
| `nullwake` | `tests/voynich_cli_m7b.rs` | 2 passed | 2 passed |
| `nullwake` | `tests/voynich_cli_m7c.rs` | 2 passed | 2 passed |
| `nullwake` | `tests/voynich_cli_m7d.rs` | 2 passed | 2 passed |
| `nullwake-research` | `src/lib.rs` | 0 passed | 0 passed |
| `nullwake-research` | `tests/m7a_foundation.rs` | 8 passed | 8 passed |
| `nullwake-research` | `tests/m7c_hypotheses_and_locking.rs` | 3 passed | 3 passed |
| `nullwake-research` | `tests/m7d_partitions_and_manifests.rs` | 5 passed | 5 passed |
| `nullwake-sim` | `src/lib.rs` | 48 passed | 48 passed |
| `nullwake-sim` | `tests/case001_preservation.rs` | 3 passed | 3 passed |
| `nullwake-sim` | `tests/gates_hardening.rs` | 9 passed | 9 passed |
| `nullwake-sim` | `tests/gates_hardening_m3a.rs` | 18 passed | 18 passed |
| `nullwake-sim` | `tests/gates_m1.rs` | 7 passed | 7 passed |
| `nullwake-sim` | `tests/gates_m2.rs` | 15 passed | 15 passed |
| `nullwake-sim` | `tests/gates_m3a.rs` | 13 passed | 13 passed |
| `nullwake-sim` | `tests/gates_m3b.rs` | 18 passed | 18 passed |
| `nullwake-sim` | `tests/gates_m4a.rs` | 20 passed | 20 passed |
| `nullwake-sim` | `tests/gates_m4b.rs` | 21 passed | 21 passed |
| `nullwake-sim` | `tests/gates_m4c.rs` | 16 passed | 16 passed |
| `nullwake-sim` | `tests/gates_m4d.rs` | 21 passed | 21 passed |
| `nullwake-sim` | `tests/gates_m5a.rs` | 18 passed | 18 passed |
| `nullwake-sim` | `tests/gates_m5b.rs` | 20 passed | 20 passed |
| `nullwake-sim` | `tests/gates_m5c.rs` | 24 passed | 24 passed |
| `nullwake-sim` | `tests/gates_m5d.rs` | 22 passed | 22 passed |
| `nullwake-sim` | `tests/gates_m5e.rs` | 24 passed | 24 passed |
| `nullwake-sim` | `tests/gates_m6a.rs` | 29 passed | 29 passed |
| `nullwake-sim` | `tests/gates_m6b.rs` | 24 passed | 24 passed |
| `nullwake-sim` | `tests/gates_m6c.rs` | 36 passed | 36 passed |
| `nullwake-sim` | `tests/gates_m6d.rs` | 43 passed | 43 passed |
| `nullwake-sim` | `tests/gates_m6e.rs` | 87 passed | 87 passed |
| `nullwake-voynich` | `src/lib.rs` | 0 passed | 0 passed |
| `nullwake-voynich` | `tests/m7b_voynich_evidence.rs` | 7 passed | 7 passed |
| `nullwake-voynich` | `tests/m7c_statistical_baselines.rs` | 3 passed | 3 passed |
| `nullwake-voynich` | `tests/m7d_held_out_verification.rs` | 10 passed | 10 passed |
| **Total** | **Workspace (incl. 0 doc-tests)** | **588 passed** | **588 passed** |

### Protected CASE-001 Preservation Verification (Before & After Both Runs)

Private archival CASE-001 preservation invariants were verified unchanged in the authoritative development repository; internal artifact paths and digests are omitted from this public distribution.

---

## 8. Dependency Graph

Verified directly via `cargo tree --depth 1` (zero external dependencies added, zero dependency on `nullwake-sim`):

```text
nullwake-research v0.1.0
├── hex v0.4.3
├── serde v1.0.229
├── serde_json v1.0.154
├── sha2 v0.10.9
├── thiserror v2.0.21
└── toml v0.8.23
[dev-dependencies]
└── tempfile v3.27.0

nullwake-voynich v0.1.0
├── nullwake-research v0.1.0
├── serde v1.0.229
├── serde_json v1.0.154
└── thiserror v2.0.21
[dev-dependencies]
└── tempfile v3.27.0
```

---

## 9. Known Limitations

1. **Software Validation Fixture Only:** The 6 staged folios (`f1r`, `f1v`, `f2r`, `f2v`, `f75r`, `f76r`) are far too small to establish manuscript-wide predictive power or discriminate among `H1`, `H2`, and `H3`. Default classification strictly remains `InsufficientEvidence`.
2. **Unquantified Predictions:** Hypotheses `H1-MECHANICAL-GENERATION`, `H2-ENCODED-NATURAL-LANGUAGE`, and `H3-HYBRID-MIXED-SYSTEM` remain at `not_yet_specified` quantitative prediction status until M8.
3. **Witness Dependence:** `W-IT2A` and `W-VT0E` both derive from Takeshi Takahashi (1999) and must never be treated as independent corroborating witnesses.
4. **Determinism Scope:** Passing deterministic execution and independent re-execution proves computational and provenance integrity relative to local inputs; it is not scientific proof of authorship, linguistic meaning, or mechanical generation.
5. **Local Trust Root Only:** SHA-256 lock and reproducibility manifest digests provide tamper detection against local files; no external timestamp authority or hardware key signing is configured.

---

## 10. M8 Prerequisites

Before beginning M8 (Mechanical-Generation Investigation):

1. Explicit authorization from the user to commit M7D and begin M8.
2. Definition of a strict complexity budget (wheel counts, symbols per wheel, transition rules, parameter counts, physical plausibility criteria) and pre-registered numerical predictions before evaluating against held-out folios.
3. Inclusion of natural-language, encoded-language, and artificial controls without optimizing solely for the mechanical-generation hypothesis.
4. Evaluation strictly preserving the held-out boundary enforced in M7D so tuning occurs only on development/validation partitions prior to confirmatory held-out scoring.
