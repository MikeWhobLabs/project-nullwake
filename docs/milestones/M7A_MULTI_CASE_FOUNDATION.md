# M7A: CASE-001 Preservation and Multi-Case Research Foundation

**Milestone:** M7A  
**Roadmap Context:** M6A–M6E remain unchanged (`M7A` CASE-001 preservation & foundation -> `M7B` Voynich evidence ingestion & transcription provenance -> `M7C` hypothesis registration & statistical baselines -> `M7D` held-out validation & reproducible reporting -> `M8` mechanical-generation investigation)  
**Baseline Commit:** `6e1a7ff` (`master`) — uncommitted local changes only (not committed or pushed)

---

## 1. Implementation Summary

### A. CASE-001 Preservation Boundary
- Modified internal candidate-manifest test helpers so workspace test runs target a `tempfile::tempdir()` instead of mutating archival CASE-001 files on disk, and added a read-only preservation check in the private development repository. *(In the public Apache-2.0 distribution, private CASE-001 archival artifacts and preservation manifests are omitted; see [`DATA_PROVENANCE.md`](../../DATA_PROVENANCE.md).)*

### B. Domain-Neutral Research Foundation (`crates/nullwake-research`)
Added workspace crate `crates/nullwake-research` with **zero dependency on `nullwake-sim`** and no new external crate dependencies:
- `src/error.rs`: `ResearchError` (`Validation`, `LifecycleViolation`, `NamespaceViolation`, `Registry`, `IntegrityMismatch`, `Io`, `Json`, `Toml`).
- `src/digest.rs`: `hash_json`, `hash_bytes`, `is_valid_sha256_hex`.
- `src/case_id.rs`: `CaseId` (strict uppercase/digit/`-`/`_` validator, 3..=64 chars), `CaseDomain`, `CaseStatus`.
- `src/namespace.rs`: `validate_safe_segment`, `CaseNamespace` (`case_root`, `output_root`, `experiment_output_dir` with traversal rejection).
- `src/manifest.rs`: `CaseManifest`, `CatalogReference`, `CaseRegistry` (rejects duplicate `case_id` and colliding `data_dir_name`/`output_dir_name`, deterministic `discover_from_cases_dir`).
- `src/lifecycle.rs`: `ExperimentLifecycleState` (`Draft` -> `Registered` -> `PredictionsLocked` -> `Running` -> `Completed` -> `Archived`, plus `Invalidated`), `LifecycleTransitionRecord`, `validate_transition` (strict forward-only DAG).
- `src/experiment.rs`: `ResearchExperimentSpec`, `InputArtifactRef`, `lock_predictions`, `revise` (creates a new `Draft` preserving original untouched), embedded `spec_digest` validation.
- `src/reproducibility.rs`: `ReproducibilityMetadata`, `ExecutionEnvironmentInfo`, `DEFAULT_INTEGRITY_NOTE`.
- `src/envelope.rs`: `ExperimentResultEnvelope<T>`, `OutcomeClassification` (`SupportedWithinTestedConstraints`, `ContradictedWithinTestedConstraints`, `Inconclusive`, `InvalidExperiment`, `InsufficientEvidence`), `compute_semantic_digest` (strips non-semantic `environment` and `semantic_digest`).
- `tests/m7a_foundation.rs` (8 tests).

### C. `CASE-002-VOYNICH` Minimal Registration
- Added `cases/CASE-002-VOYNICH/case_manifest.json` (`case_id = "CASE-002-VOYNICH"`, `domain = "manuscript_corpus_investigation"`, `status = "proposed"`, `namespace = CASE-002-VOYNICH`, embedded `manifest_digest = 03f0002bf00abad0f215213eb5d44c219e2bc88077081fc58a80aa7e0d17fdf4`).
- Added `cases/CASE-002-VOYNICH/README.md` documenting M7A scope and non-negotiable epistemic boundaries.

### D. Minimal `nullwake case` CLI
- Added `nullwake-research` dependency to `crates/nullwake/Cargo.toml`.
- Added `CaseCommands` (`list`, `inspect`, `validate`) to `crates/nullwake/src/main.rs` without altering any existing CLI command or output contract.
- `build_case_registry` discovers `cases/*/case_manifest.json` (loading `CASE-002-VOYNICH`) and provides a read-only in-memory descriptor for `CASE-001-DYATLOV` without touching `cases/CASE-001-DYATLOV/`.
- Added CLI integration tests in `crates/nullwake/tests/case_cli_m7a.rs` (3 tests).

---

## 2. Architecture Decisions

1. **Additive Crate Composition (`nullwake-research` separate from `nullwake-sim`):**
   - `nullwake-research` introduces zero dependency on `nullwake-sim`, avoiding any entanglement with Dyatlov physical simulation types (`ExperimentConfig`, `SimulationEngine`, `TerrainConfig`, `AgentConfig`).
   - Generalized plugin infrastructure, databases, and service layers were intentionally avoided.
2. **Deferral of `crates/nullwake-voynich` to M7B:**
   - Basic `CASE-002-VOYNICH` registration requires only `CaseManifest` and `CaseRegistry` in `nullwake-research`. Creating an empty `nullwake-voynich` crate in M7A would add boilerplate without domain functionality; it is deferred to M7B alongside manuscript ingestion and transcription witnesses.
- **Reuse & Coupling Assessment:** `evidence/*` and generic `evidence/ingest/{artifact,acquisition,locator,transcription,translation,extraction,review,ingest_catalog}.rs` depend only on `crate::error` and `crate::hashutil` (isolated cleanly from private case modules). `hypothesis/*` comparison/fixture types import `SimulationResult` and `AllocationOutcome` cleanly via `nullwake-sim` without introducing dependencies into `nullwake-research`.

---

## 3. Dependency Graph

Verified via `cargo tree -p nullwake-research` and `cargo tree --workspace --depth 1`:

```text
nullwake v0.1.0
├── clap v4.6.8
├── nullwake-research v0.1.0
│   ├── hex v0.4.3
│   ├── serde v1.0.229
│   ├── serde_json v1.0.154
│   ├── sha2 v0.10.9
│   ├── thiserror v2.0.21
│   └── toml v0.8.23
├── nullwake-sim v0.1.0
├── serde_json v1.0.154
└── thiserror v2.0.21
```

```mermaid
flowchart LR
    CLI["nullwake CLI"] --> RES["nullwake-research (domain-neutral foundation)"]
    CLI --> SIM["nullwake-sim (CASE-001 & physics)"]
    RES -. "isolated: zero dependency" .- SIM
```

`nullwake-research` has **no** direct or transitive dependency on `nullwake-sim`, `libm`, `rand`, `rand_chacha`, or `ureq`.

---

## 4. Test Results

Executed `cargo test --workspace` **twice consecutively** after final code edits:

- **Run #1:** **554 passed, 0 failed, 0 ignored** (26 test binaries + doc-tests; `gates_m3b_http.rs` remains feature-gated behind `live-inference`).
- **Run #2 (repeated run):** **554 passed, 0 failed, 0 ignored**.

| Test Suite | Passed | Failed | Ignored | Notes |
|---|---:|---:|---:|---|
| `nullwake-research` (`tests/m7a_foundation.rs`) | 8 | 0 | 0 | New M7A foundation tests |
| `nullwake` (`tests/case_cli_m7a.rs`) | 3 | 0 | 0 | New M7A CLI & compatibility tests |
| `nullwake-sim` (`tests/case001_preservation.rs`) | 3 | 0 | 0 | New read-only CASE-001 preservation gates |
| `nullwake` (`tests/ingest_review_cli_batch.rs`) | 7 | 0 | 0 | Existing CASE-001 CLI review gates |
| `nullwake-sim` unit tests (`src/lib.rs`) | 48 | 0 | 0 | Includes updated `d067_lock_candidate_and_five_regression_guards` |
| `nullwake-sim` M1–M6E & hardening gates (`gates_*.rs`) | 485 | 0 | 0 | All existing regression gates unchanged |
| **Total** | **554** | **0** | **0** | Verified identically across Run #1 & Run #2 |

### CLI Smoke Verification
- `cargo run -p nullwake -- case list` -> listed `CASE-001-DYATLOV` (`historical_physical_reconstruction`, `baseline_frozen`) and `CASE-002-VOYNICH` (`manuscript_corpus_investigation`, `proposed`).
- `cargo run -p nullwake -- case inspect --case CASE-002-VOYNICH` -> emitted valid JSON matching `cases/CASE-002-VOYNICH/case_manifest.json`.
- `cargo run -p nullwake -- case validate --manifest cases/CASE-002-VOYNICH/case_manifest.json` -> `OK  case_id=CASE-002-VOYNICH schema=1.0.0 digest=03f0002bf00abad0f215213eb5d44c219e2bc88077081fc58a80aa7e0d17fdf4 embedded_digest=true`.

---

## 5. CASE-001 Preservation Evidence

Private archival CASE-001 preservation invariants were verified unchanged in the authoritative development repository; internal artifact paths and digests are omitted from this public distribution (see [`DATA_PROVENANCE.md`](../../DATA_PROVENANCE.md)).

---

## 6. Known Limitations

1. **Contract & Integrity Verification Only:** M7A tests verify schema validation, lifecycle transition enforcement, namespace isolation, and local SHA-256 integrity; they do **not** constitute full cross-platform scientific reproducibility verification or statistical validation.
2. **No External Trust Root:** `CaseManifest`, `ResearchExperimentSpec`, and `ExperimentResultEnvelope` use local SHA-256 digests (`trust_limitation` explicitly states no external timestamp or reviewer authentication root exists).
3. **Read-Only CASE-001 CLI Descriptor:** `nullwake case list/inspect` synthesizes a read-only `CaseManifest` for `CASE-001-DYATLOV` in memory rather than adding a `case_manifest.json` inside `cases/CASE-001-DYATLOV/`, preserving the frozen directory untouched.
4. **Local Hash Helper Mirroring:** `nullwake-research::digest` mirrors `nullwake-sim::hashutil` temporarily until shared extraction is approved.
5. **No Domain Corpus or Analysis Yet:** No Voynich folios, transcriptions, hypotheses, statistical metrics, held-out splits, or mechanical generators exist yet (deferred to M7B–M8).

---

## 7. M7B Prerequisites

Before authorizing **M7B (Voynich evidence ingestion and transcription provenance)**:
1. Approve introducing `crates/nullwake-voynich` (depending only on `nullwake-research` and, if approved, a shared provenance crate).
2. Decide whether to approve extracting `hashutil` and generic `evidence::ingest::{artifact,acquisition,locator,transcription,review}` / `evidence::provenance` out of `nullwake-sim` into a shared crate (or whether `nullwake-voynich` should stay decoupled with a minimal text-witness ingestion model).
3. Identify and approve the specific Voynich source datasets/witnesses to acquire or stage locally with verifiable provenance, licensing, and distinct transcription witness lineage (separating EVA alphabet conventions from IVTFF file format).
