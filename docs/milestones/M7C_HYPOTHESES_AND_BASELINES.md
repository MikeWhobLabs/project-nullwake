# M7C: Hypothesis Registration and Statistical Baselines

**Milestone:** M7C  
**Prior Milestone Commit (M7B):** `f9d80c50e15c26bd1b8162f6c445b17f81e2b52f` (`feat(nullwake): add Voynich evidence and transcription provenance (M7B)`)  
**M7C State:** Uncommitted local implementation and verification (not committed or pushed)  
**Scope:** Domain-neutral hypothesis registration (`H1`, `H2`, `H3`), canonical float-free locked experimental definitions, deterministic exact-count Voynich baseline measurements, explicit evidentiary classifications & uncertainty-exclusion buckets, cross-witness comparison with lineage/independence enforcement, and additive `nullwake voynich` CLI commands. No M7D held-out evaluation or M8 mechanical generators are implemented.

---

## 1. Implemented Capabilities

### A. Domain-Neutral Research Foundation (`crates/nullwake-research`)
- `src/hypothesis.rs`: `RegisteredHypothesis`, `PredictionSpec` (`NotYetSpecified` | `Specified`), and `HypothesisRegistry` enforcing non-empty assumptions, potential falsifiers, required evidence, known limitations, immutable registration metadata (`registration_version`, `registered_at_utc`), and SHA-256 `content_digest` / `registry_digest`.
- `src/locked_experiment.rs`: `LockedExperimentDefinition`, `CanonicalParamValue` (integer/unsigned/bool/text/list — **zero floating-point fields**), `MeasurementDefinitionRef`, `PlannedComparisonSpec`, strict `Draft` -> `Registered` -> `PredictionsLocked` lifecycle, `write_locked_no_overwrite`, and `revise()` creating a new `Draft` without mutating the original locked specification.

### B. Voynich Statistical Baselines, Epistemic Classification & Comparisons (`crates/nullwake-voynich`)
- `src/epistemic.rs`:
  - `MeasurementEvidentiaryStatus` (`direct_count_from_transcription`, `affected_by_normalization`, `affected_by_uncertain_transcription`, `interpretation_dependent`, `unsupported_or_unavailable`).
  - `MeasurementUnitLayer` (`transcription_symbols`, `normalized_units`, `manuscript_glyph_interpretation`).
  - `UncertaintyExclusionCounts` separating `unknown_glyph_tokens` (`?`), `ambiguous_alternative_tokens` (`[alt:alt]`, `{...}`, `@nnn;`), `uncertain_boundary_tokens` (`,`), `missing_observations`, and `total_excluded_tokens`.
- `src/baseline.rs`: Five deterministic exact-count measurements (`compute_witness_baseline`) plus locked experiment runner (`run_locked_baseline_experiment`), `CorpusScopeLimitations`, and `VoynichBaselineReport`.
- `src/compare.rs`: `compare_witness_baselines` preserving witness IDs and lineage (`assess_witness_pair_independence`), emitting explicit corroboration warnings for `Dependent` and `Unknown` witness pairs, comparing folio line counts without forced alignment, and rejecting incompatible alphabets or normalization profiles.

### C. Additive CLI Commands (`crates/nullwake/src/main.rs`)
Added to `nullwake voynich`:
- `list-hypotheses`
- `inspect-hypothesis`
- `validate-experiment`
- `lock-experiment` (transitions `Draft` -> `Registered` -> `PredictionsLocked` and refuses overwriting existing locked files)
- `run-baseline`
- `inspect-report`

---

## 2. Architecture Decisions

1. **Additive Modules in `nullwake-research` Without Refactoring `nullwake-sim`:** Existing `nullwake-sim::hypothesis` types are coupled to `SimulationResult`, `ENGINE_VERSION`, and physical simulation observables (`ObservableKind`). Rather than refactoring `nullwake-sim`, M7C adds domain-neutral `hypothesis` and `locked_experiment` modules in `nullwake-research`, keeping `nullwake-sim` and CASE-001 completely untouched.
2. **Float-Free Canonical Digest Strategy (`canonical_btreemap_json_no_floats_sha256`):** All locked experiment definitions, baseline measurements, witness comparisons, and baseline reports use `BTreeMap` ordering and integer (`u64`/`usize`/`i64`), boolean, and string values only—eliminating IEEE-754 floating-point serialization drift across platforms.
3. **Strict Separation of Symbol Layers & Uncertainty Buckets:** Confirmed counts exclude any token containing `?`, `[alt:alt]`, `{...}`, `@nnn;`, or `,` (under conservative profiles). Excluded tokens are accounted in separate category counters rather than merged or silently dropped.

---

## 3. Hypothesis Registry (`cases/CASE-002-VOYNICH/hypotheses/hypothesis_registry.json`)

**Registry ID:** `CASE-002-HYP-M7C-V1`  
**Registry Digest:** `a92308caf69952fa7e662261fc5e88cb627a713cd3b0c73e67fc0abab19bcc42` (`file_sha256 = 4ea68f66918f3fc5cb8f2141ceea0c176fbb0325916aa4084ce58723ea533d28`)

| Hypothesis ID | Mechanism Family | Predictions | Content Digest |
|---|---|---|---|
| `H1-MECHANICAL-GENERATION` | `mechanical_or_algorithmic_generation` | `not_yet_specified` (deferred to M7D/M8) | `7b030cbe7b1a6326336eeafc30e70b27a4a3a5d3244da1520255e695864afd7e` |
| `H2-ENCODED-NATURAL-LANGUAGE` | `encoded_natural_language` | `not_yet_specified` (deferred to M7D/M8) | `7e8ce6cd6c4091783eb913060a501c1024ad2c77fbb622e0dc3bb0b72303ff27` |
| `H3-HYBRID-MIXED-SYSTEM` | `hybrid_or_mixed_system` | `not_yet_specified` (deferred to M7D/M8) | `7e98b0922a193017c022ed239e0f259bfb912d6d2bca54d84b622da63cf276d3` |

No numerical predictions were fabricated and no likelihoods or support scores were assigned.

---

## 4. Experimental Definition Format (`cases/CASE-002-VOYNICH/experiments/exp_m7c_baseline_v1.locked.json`)

- **Experiment ID:** `exp-m7c-baseline-v1`
- **Lifecycle State:** `PredictionsLocked`
- **Lock Digest:** `6471a039e5460e3aef56732eed5ff1ecbfaa1b1c1796d4f8a5f5453347ec4f22` (`file_sha256 = be2290edacc301ca7652b459aa4b2c7861b475e9d270d4fadb38243f836aabe1`)
- **Bound Digests:**
  - `hypothesis_registry_digest`: `a92308caf69952fa7e662261fc5e88cb627a713cd3b0c73e67fc0abab19bcc42`
  - `corpus_catalog_digest`: `9f498f46233878413603a20d4d2fdc6bfe395bb004230ed3124777444ff32888`
  - `norm-eva-conservative-v1`: `10b379638fbf555adba14a1555a5dbbb368a31b6061441a5c47a7776db909d51`
  - `norm-eva-split-uncertain-space-v1`: `5b64e1714dd679c15934c29d95ca0e9dbbd14ac2b5c99984f5b874bb0e3ed550`
  - `norm-currier-conservative-v1`: `7a43cf20e6f04cb8036e26c88ca3f4952b576871ae4688a02fb93d86418ea475`
- **Planned Comparisons:** `CMP-ZL3B-IT2A-CONS` (`W-ZL3B` vs `W-IT2A` under `norm-eva-conservative-v1`, `Independent`) and `CMP-IT2A-VT0E-CONS` (`W-IT2A` vs `W-VT0E` under `norm-eva-conservative-v1`, `Dependent` non-independent negative control).

---

## 5. Statistical Measurement Definitions

| ID | Measurement | Unit Layer | Evidentiary Status | Scope & Constraints |
|---|---|---|---|---|
| `M1-GLYPH-FREQ` | Transcription-symbol frequency (per-folio + total) | `transcription_symbols` | `affected_by_uncertain_transcription` (or `direct_count_from_transcription` if 0 excluded) | Confirmed tokens only; EVA chars are transcription symbols, not 1:1 medieval glyphs |
| `M2-TOKEN-LEN` | Token-length histogram (`min`, `max`, exact counts) | `normalized_units` | `affected_by_uncertain_transcription` | Depends on `.` / `,` word-boundary normalization |
| `M3-TOKEN-FREQ` | Confirmed token-type counts, hapax, repeated types, top-20 | `normalized_units` | `affected_by_uncertain_transcription` | Exact normalized string counts; does not equate tokens with linguistic words |
| `M4-GLYPH-POS` | Within-token symbol positions (`single`, `initial`, `medial`, `final`) | `transcription_symbols` | `affected_by_uncertain_transcription` | Depends on token segmentation and transcription alphabet |
| `M5-CHAR-NGRAM` | Character bigrams (`n=2`) and trigrams (`n=3`) | `transcription_symbols` | `affected_by_uncertain_transcription` | Computed strictly within confirmed tokens (never across token or line boundaries) |

---

## 6. Sample Baseline Results (6-Folio Validation Fixture Only)

Running `nullwake voynich run-baseline --spec cases/CASE-002-VOYNICH/experiments/exp_m7c_baseline_v1.locked.json` produces deterministic `VoynichBaselineReport` with `report_digest = 595ad9af793f5797db6784687afac49e30dfa11a8216dbac2890bd2fb781619e` and `outcome_classification = InsufficientEvidence`:

| Witness @ Profile | Lines | Raw Tokens | Confirmed Tokens | Excluded (Unk / Ambig / Boundary) | Unique Types | Confirmed Symbols | Bigrams / Trigrams |
|---|---:|---:|---:|---:|---:|---:|---:|
| `W-ZL3B@norm-eva-conservative-v1` | 170 | 1,352 | 1,221 | 131 (`6` / `30` / `100`) | 553 | 5,980 | 4,759 / 3,560 |
| `W-ZL3B@norm-eva-split-uncertain-space-v1` | 170 | 1,461 | 1,426 | 35 (`6` / `30` / `0`) | 595 | 6,700 | 5,274 / 3,897 |
| `W-IT2A@norm-eva-conservative-v1` | 168 | 1,440 | 1,429 | 11 (`11` / `0` / `0`) | 599 | 6,805 | 5,376 / 3,976 |
| `W-VT0E@norm-eva-conservative-v1` | 168 | 1,438 | 1,438 | 0 (`0` / `0` / `0`) | 602 | 6,835 | 5,397 / 3,989 |
| `W-CD2A@norm-currier-conservative-v1` | 160 | 1,386 | 1,350 | 36 (`36` / `0` / `0`) | 605 | 5,441 | 4,091 / 2,773 |

*(Also computed: `W-IT2A@norm-eva-split-uncertain-space-v1` = 1,429 confirmed tokens and `W-VT0E@norm-eva-split-uncertain-space-v1` = 1,438 confirmed tokens, identical to conservative because neither contains `,` in the 6-folio excerpt.)*

**Planned Comparisons:**
- `CMP-ZL3B-IT2A-CONS` (`W-ZL3B` vs `W-IT2A`): `relation = independent`, `shared_token_types = 504`, `left_only = 49`, `right_only = 95`, no corroboration warning.
- `CMP-IT2A-VT0E-CONS` (`W-IT2A` vs `W-VT0E`): `relation = dependent` (shared Takahashi 1999 lineage), `shared_token_types = 599`, `left_only = 0`, `right_only = 3`, explicit `NON_INDEPENDENT_WITNESSES` warning emitted.

---

## 7. Epistemic Limitations

1. **Software-Validation Fixture Only:** Only 6 folios (`f1r`, `f1v`, `f2r`, `f2v`, `f75r`, `f76r` across `text_only`, `herbal`, `biological`) are included; >230 folios and 5+ manuscript sections are excluded. Results must not be extrapolated to the full Voynich Manuscript.
2. **Normalization Sensitivity:** Promoting `,` to `.` in `W-ZL3B` adds +205 confirmed tokens (+12.0% confirmed symbols), demonstrating that token counts and token-length distributions depend directly on transcription and normalization choices.
3. **No Hypothesis Scoring:** `H1`–`H3` have `not_yet_specified` predictions in M7C; `outcome_classification` is strictly `insufficient_evidence`.
4. **Cross-Alphabet Incompatibility:** `W-CD2A` (`Currier`) cannot be directly compared against `W-ZL3B`/`W-IT2A` (`EVA`) without an explicit, versioned transcription mapping table.

---

## 8. Test Results & CASE-001 Preservation

### Workspace Test Runs (`cargo test --workspace`)

Executed **twice consecutively** after all M7C edits (`gates_m3b_http.rs` remains feature-gated behind `live-inference`):

- **Run #1:** **571 passed, 0 failed, 0 ignored**
- **Run #2:** **571 passed, 0 failed, 0 ignored**

| Suite | Passed | Failed | Ignored | Notes |
|---|---:|---:|---:|---|
| `nullwake-research` (`tests/m7c_hypotheses_and_locking.rs`) | 3 | 0 | 0 | Hypothesis registration, lock lifecycle, no-overwrite, revision, tamper, on-disk verification |
| `nullwake-voynich` (`tests/m7c_statistical_baselines.rs`) | 3 | 0 | 0 | Deterministic counts, uncertainty buckets, normalization sensitivity, lineage warnings, cross-alphabet rejection, locked baseline execution |
| `nullwake` (`tests/voynich_cli_m7c.rs`) | 2 | 0 | 0 | `list-hypotheses`, `inspect-hypothesis`, `validate-experiment`, `lock-experiment`, `run-baseline`, `inspect-report`, M7A/M7B intact |
| M7A + M7B + CASE-001 + `nullwake-sim` baseline suites | 563 | 0 | 0 | All prior tests unchanged and passing |
| **Total (Run #1 & Run #2)** | **571** | **0** | **0** | Identical across both consecutive runs |

### Protected CASE-001 Artifact Verification (Before & After Both Runs)

Private archival CASE-001 preservation invariants were verified unchanged in the authoritative development repository; internal artifact paths and digests are omitted from this public distribution.

---

## 9. Dependency Graph

Verified via `cargo tree -p nullwake-research --depth 1`, `cargo tree -p nullwake-voynich --depth 1`, and `cargo tree --workspace --depth 1`:

```mermaid
flowchart LR
    CLI["nullwake (CLI)"] --> RES["nullwake-research"]
    CLI --> VOY["nullwake-voynich"]
    CLI --> SIM["nullwake-sim (CASE-001)"]
    VOY --> RES
    VOY -. "isolated: zero dependency" .- SIM
    RES -. "isolated: zero dependency" .- SIM
```

Neither `nullwake-research` nor `nullwake-voynich` has any direct or transitive dependency on `nullwake-sim`, and zero external dependencies were added in M7C.

---

## 10. M7D Prerequisites

Before authorizing **M7D (Held-out validation and reproducible reporting)**:
1. Review and authorize committing M7C changes (`crates/nullwake-research`, `crates/nullwake-voynich`, `cases/CASE-002-VOYNICH/`, `crates/nullwake`, `docs/milestones/M7C_HYPOTHESES_AND_BASELINES.md`).
2. Approve expanding the CASE-002 corpus (if desired for M7D) with strict folio/quire-level development vs. held-out split definitions locked before examining held-out folios (preventing token-level leakage).
3. Define specific, falsifiable `PredictionSpec::Specified` predictions for `H1`–`H3` (and control datasets) prior to running held-out evaluation in M7D/M8.
