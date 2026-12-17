# M8B: Research Corpus and Evaluation Infrastructure

**Status:** Complete (uncommitted pending review; zero candidate generators implemented; nothing pushed)  
**M8A Predecessor Commit:** `ce16383cbca1ef57824bc2c266edd9e547821fa5` (`docs(nullwake): design mechanical-generation investigation (M8A)`)  
**Primary Objective:** Establish an independently verified, multi-quire Voynich research corpus (80 folios across 6 complete quires and 4 transcription witnesses), catalog-verified multi-axis partition enforcement, model-independent research observables, correlated block-bootstrap uncertainty estimation, and strict Dev/Val vs. Locked Held-Out access separation.

---

## 1. Corpus Inventory

Prior to M8B work, M8A was verified (588/588 tests, CASE-001 hashes intact) and committed locally at `ce16383cbca1ef57824bc2c266edd9e547821fa5`.

The M8B research corpus lives independently under `cases/CASE-002-VOYNICH/research_corpus/` (`corpus_id = "VOYNICH-M8B-RESEARCH-80F"`, `catalog_digest = e102ecf46601981e46e4e92fe45fe61b795cdc59f828ac6a1ad5f7dedbaf0ed1`, file SHA-256 `dab43f379b0d683726f87bd775584a05a99d01bafe5665b81cd013e0cf09ccea`), leaving the M7B/M7D 6-folio validation fixture untouched:

| Witness / Source | URL & Maintainer | License & Retrieval (UTC) | Scope Staged | Staged Raw File SHA-256 | Upstream Full-File SHA-256 |
|---|---|---|---|---|---|
| `W-ZL3B` / `SRC-VOYNICHNU-ZL3B-M8B` | [voynich.nu/data/ZL3b-n.txt](https://www.voynich.nu/data/ZL3b-n.txt) (Rene Zandbergen & Gabriel Landini; v3b 13/05/2025, `Last-Modified: Thu, 05 Jun 2025 00:03:05 GMT`) | CC0 1.0 (`2026-12-16T18:25:00Z`) | **80 folios**, 2064 lines (`EVA`, `Eva-`) | `b28cfcb2d08ef357c0384106d5116df9075f23fad517cb0b84b59a9d1cf870ee` | `bf5b6d4ac1e3a51b1847a9c388318d609020441ccd56984c901c32b09beccafc` |
| `W-IT2A` / `SRC-VOYNICHNU-IT2A-M8B` | [voynich.nu/data/IT2a-n.txt](https://www.voynich.nu/data/IT2a-n.txt) (Takeshi Takahashi via Stolfi 1999 interlinear; `Last-Modified: Wed, 25 Jun 2025 07:09:22 GMT`) | CC0 1.0 (`2026-12-16T18:25:00Z`) | **80 folios**, 2059 lines (`EvaBasic`, `EvaT`) | `c23c2707ae2d754c2d6eb5c56b777e09b7d4edd245ea8d708dfb9a23689332af` | `7f27a8b0feed8f6de0a99900df6bf912dd1d295c38e5f830bac8b41c3f536fb5` |
| `W-VT0E` / `SRC-VOYNICHNU-VT0E-M8B` | [voynich.nu/data/VT0e-n.txt](https://www.voynich.nu/data/VT0e-n.txt) (Takahashi via voynichese.com; `Last-Modified: Wed, 25 Jun 2025 07:09:41 GMT`) | CC0 1.0 (`2026-12-16T18:25:00Z`) | **80 folios**, 2059 lines (`EvaBasic`, `EvaT`) | `150078364ae8aed1571dd07697afbfd2987f551a0c0085f9dab557181b3468f9` | `e13ba5e073cae54722bc095db8eb9a1aa9c7105f45a70f66a0aad236077f2426` |
| `W-CD2A` / `SRC-VOYNICHNU-CD2A-M8B` | [voynich.nu/data/CD2a-n.txt](https://www.voynich.nu/data/CD2a-n.txt) (Prescott Currier & Mary D'Imperio; `Last-Modified: Sat, 04 Nov 2023 02:02:13 GMT`) | CC0 1.0 (`2026-12-16T18:25:00Z`) | **52 folios** (`Q1, Q6, Q13`), 1268 lines (`Currier`, `Curr`) | `6bc6b457797258d93124897a6e4d4eeafde2244c0afb500e2e6ac4fedd77ba96` | `edc18e6de699c50d575925d4f469685ccbbe22c9755b9b8a3b002f83253cbde5` |
| `SRC-BEINECKE-MS408` | Yale Beinecke MS 408 catalog record `2002046` | Public domain facsimile ref (not mirrored locally) | 80-folio scope metadata reference | External reference | External reference |

*Transformations applied at extraction:* Verbatim subset extraction by folio block preserving `#=IVTFF` header + all folio headers and locus lines, normalized CRLF $\to$ LF without repairing glyphs, loci, or uncertainty tags.

---

## 2. Coverage Analysis

The 80 staged folios span **6 complete contiguous quires** and **18 complete conjunctive bifolia** across four codicological sections, Currier A/B/`Unknown`, and all five Davis scribal hands:

| Quire (`$Q`) | Folios | Bifolia | Codicological Section | Page Layout (`$I`) | Currier Lang (`$L`) | Davis Hand (`$H`) | `CD2a-n` Coverage | Partition Assignment |
|---|---|---|---|---|---|---|---|---|
| `Q1` (`$Q=A`) | 16 (`f1r`–`f8v`) | 4 (`Q1-B1`..`Q1-B4`) | `herbal` | `H` (15), `T` (`f1r`) | `A` | `1` | 16/16 | `Development` |
| `Q6` (`$Q=F`) | 16 (`f41r`–`f48v`) | 4 (`Q6-B1`..`Q6-B4`) | `herbal` | `H` (16) | `A` (8), `B` (8) | `1` (8), `2` (4), `5` (4) | 16/16 | `Development` |
| `Q17` (`$Q=Q`) | 10 (`f93r`–`f96v`, incl. `f95` foldouts) | 2 (`Q17-B1`..`Q17-B2`) | `herbal` | `H` (10) | `A` (4), `B` (6) | `1` (4), `3` (6) | 0/10 (omitted explicitly) | `Development` |
| `Q19` (`$Q=S`) | 10 (`f99r`–`f102v1`) | 2 (`Q19-B1`..`Q19-B2`) | `pharmaceutical` | `P` (10) | `A` (10) | `1` (10) | 0/10 | `Validation` |
| `Q11` (`$Q=K`) | 8 (`f71r`–`f72v1` zodiac foldout) | 1 (`Q11-B1`) | `astrological` | `Z` (8) | **`None` (`$L=?`, explicit unknown)** | `4` (8) | 0/8 | `Validation` |
| `Q13` (`$Q=M`) | 20 (`f75r`–`f84v`) | 5 (`Q13-B1`..`Q13-B5`) | `biological` | `B` (19), `T` (`f76r`) | `B` (20) | `2` (20) | 20/20 | `HeldOut` |

---

## 3. Metadata Provenance

Every `FolioMetadata` entry inside [`corpus_catalog_m8b_v1.json`](../../cases/CASE-002-VOYNICH/research_corpus/corpus_catalog_m8b_v1.json) stores independently verified IVTFF metadata fields in [`crates/nullwake-voynich/src/folio.rs`](../../crates/nullwake-voynich/src/folio.rs):
- Separates `illustration_type` (`$I`) from `codicological_section` (`$Q` gathering), `quire` (`Q1..Q19`), `bifolium_id` (`Q1-B1..Q19-B2` derived directly from `$Q` + `$B`), `currier_language_tag`, and `davis_hand_tag`.
- Never infers missing Currier language tags from adjacent folios (`Q11` carries `currier_language_tag: null` and explicit `metadata_uncertainties`).
- `FolioMetadata::resolved_group_value(constraint)` classifies `?`, `@`, `"unknown"`, `"disputed"`, or `None` as `GroupResolution::UnknownOrDisputed(...)`.

---

## 4. Witness Independence Assessment

- **Confirmed Independent Primary Witnesses:** `W-ZL3B` (EVA), `W-IT2A` (Takahashi/Stolfi EvaBasic), and `W-CD2A` (Currier-D'Imperio 1976 punchcard). Each is retained separately; `W-CD2A`'s missing 28 folios (`Q11, Q17, Q19`) are explicitly logged in `missing_partition_coverage` rather than imputed.
- **Confirmed Non-Independent Derivative Control (`PairwiseIndependence::Dependent`):** `W-VT0E` shares Takeshi Takahashi's 1999 transcription with `W-IT2A` (`voynich.nu/data/000_README.txt`) and is tagged strictly `derivative_sensitivity_control_only`.
- **Cross-Alphabet Guard:** Direct comparison between `W-CD2A` (`Currier`) and EVA witnesses is rejected unless explicitly mapped, whereas `Eva` and `EvaBasic` share canonical lower-case EVA normalization (`alphabets_compatible_for_direct_comparison`).

---

## 5. Partition Enforcement & Access Isolation

1. **Multi-Axis Constraints ([`partition.rs`](../../crates/nullwake-research/src/partition.rs) & [`held_out.rs`](../../crates/nullwake-voynich/src/held_out.rs)):**
   - Supports `GroupingConstraint`: `folio`, `bifolium`, `quire`, `section`, `scribal_hand`, `currier_language`.
   - `validate_partition_against_corpus` resolves every enforced constraint directly from `catalog.folios`, rejecting any self-declared `declared_groups` mismatch, rejecting any shared group value spanning multiple `PartitionRole`s, and applying `UnknownGroupPolicy` (`reject_unknown` vs. `allow_explicit_unknown`, never silently pooling unknown folios together).
   - M8B partition [`part_m8b_80f_quire_section_v1.json`](../../cases/CASE-002-VOYNICH/research_corpus/partitions/part_m8b_80f_quire_section_v1.json) enforces `["folio", "bifolium", "quire", "section"]` under `reject_unknown` (`partition_digest = 0c207222639893f8860a883027d839dd44e4bfb5162b1189094ad1ca872555c9`). Note: `scribal_hand` and `currier_language` intentionally appear across multiple sections/quires (e.g., `Hand 1` wrote both Herbal Q1 and Pharmaceutical Q19), so enforcing `Hand`/`Language` requires keeping shared hands/languages together when chosen and triggers rejection when cross-partition!
2. **Access-Separated Protocol ([`eval_protocol.rs`](../../crates/nullwake-voynich/src/eval_protocol.rs)):**
   - `DevelopmentValidationView` loads ONLY `Development` and `Validation` folios and rejects any query targeting `PartitionRole::HeldOut` (structurally isolating future M8C model-fitting interfaces).
   - `LockedHeldOutEvaluationRunner` requires a `PredictionsLocked` [`LockedExperimentDefinition`](../../cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m8b_research_eval_v1.locked.json) (`lock_digest = a357a38762609edf8c2aa39201224d7bfb5a890d6faa2b131bfb6ab56911f237`) and exposes `verify_research_evaluation_bundle` for full raw-byte re-execution verification.

---

## 6. Metric Definitions & Empirical 80-Folio Summary

Implemented in [`crates/nullwake-voynich/src/metrics.rs`](../../crates/nullwake-voynich/src/metrics.rs) using float-free scaled integers (`micro_bits`, `ppm`, `milli`) over confirmed tokens only:

- **Conditional Symbol Entropy ($H_1, H_2$):** Within-token MLE (plus optional Laplace smoothing with documented $\alpha$ and observed $|\Sigma|$), excluding uncertain tokens cleanly (`?`, `[alt:alt]`, `{...}`, `@nnn;`, and `,` under conservative profiles).
- **Token-Position Shares:** `single_ppm`, `initial_ppm`, `medial_ppm`, `final_ppm` per symbol plus `mean_token_len_milli`.
- **Line-Position Effects:** `line_initial_confirmed_tokens`, `line_medial_confirmed_tokens`, `line_final_confirmed_tokens`, per-slot mean lengths, and Total Variation Distance (`initial_vs_medial_first_symbol_tvd_ppm`, `final_vs_medial_last_symbol_tvd_ppm`).
- **Repetition-Distance & Neighbor Edits:** Within-folio token recurrence buckets (`d=1`, `2..=5`, `6..=20`, `21..=100`, `>100`) and same-line adjacent confirmed pairs with exact Levenshtein distance $= 1$ (`adjacent_edit_1_ppm`).
- **Cross-Folio Vocabulary & Group Variation:** TTR, hapax counts, document-frequency buckets (`df=1`, `2..=5`, `>=6`), mean pairwise folio Jaccard (`ppm`), and breakdowns by `codicological_section`, `currier_language`, and `davis_hand` keeping `"unknown"` isolated.

### Empirical CLI Sample (`exp-m8b-research-eval-v1`, seed=`0`, replicates=`200`)

- **Report Digest:** `cf98e0d97451d53f5110796ab768ee12f1f452d338cc736c375e695039e95cac`
- **Manifest Deterministic Digest:** `4cf0c1781c52d13bf56dc4f8530ebd8868019f7a8694ec4afaad76bd2feaf8e7`

| Partition | `ZL3b-n` (Cons.) Folios / Lines / Confirmed / Excluded | $H_1$ (bits) | $H_2$ (bits) & Folio 95% CI | Mean Len | Line-Init TVD (ppm) | Adj. Edit-1 (ppm) | TTR / Pairwise Jaccard (ppm) | Sensitivity (`ZL3B_SPLIT` / `IT2A` / `VT0E` / `CD2A`) |
|---|---|---|---|---|---|---|---|---|
| `Development` (Herbal `Q1, Q6, Q17`) | `42` / `563` / `3541` (`381` excl) | `3.848` | `2.141` (`[2.089, 2.168]`) | `5.006` | `328,268` | `40,589` | `423,327` / `59,800` | Split `conf=4009`, `H2=2.140`; `IT2A` `4139`, `H2=2.173`; `VT0E` `4156` (`0` excl); `CD2A` (`32f`): `3091`, `H2=2.520` |
| `Validation` (`Q19` Pharm. + `Q11` Astrol.) | `18` / `504` / `1991` (`299` excl) | `3.733` | `2.160` (`[2.077, 2.197]`) | `5.346` | `334,787` | `36,684` | `516,826` / `68,981` | Split `conf=2342`, `H2=2.163`; `IT2A` `2402`, `H2=2.256`; `VT0E` `2459` (`0` excl); `CD2A`: `0` folios (omitted cleanly) |
| `HeldOut` (`Q13` Biological) | `20` / `917` / `5936` (`542` excl) | `3.799` | `1.707` (`[1.662, 1.736]`) | `5.186` | `286,441` | `37,951` | `233,827` / `182,932` | Split `conf=6823`, `H2=1.713`; `IT2A` `6911`, `H2=1.753`; `VT0E` `6915` (`0` excl); `CD2A` (`20f`): `6422`, `H2=1.923` |

---

## 7. Statistical Uncertainty Methods

- **Correlated Block Resampling:** Deterministic SplitMix64 (`u64` seed) resamples whole **folios** and whole **quires** with replacement rather than treating adjacent tokens independently.
- **Sample-Size Sufficiency Guards:** Requires $\ge 5$ folios for folio bootstrap and $\ge 3$ quires for quire bootstrap. In the 80-folio partition:
  - `Development` (`3` quires): `quire_bootstrap.sufficient_sample_size = true` ($H_2$ 95% CI `[2.061, 2.141]` bits).
  - `Validation` (`2` quires) and `HeldOut` (`1` quire): `sufficient_sample_size = false` with explicit `insufficiency_note` warning readers not to over-interpret narrow 1–2 quire resampling intervals.

---

## 8. Test Results & Preservation Checks

### Consecutive Full Workspace Runs (`cargo test --workspace`)

Both Run #1 and Run #2 passed identically with **593 passed, 0 failed, 0 ignored**:
- `nullwake`: `case_cli_m7a` (3), `ingest_review_cli_batch` (7), `voynich_cli_m7b` (2), `voynich_cli_m7c` (2), `voynich_cli_m7d` (2), **`voynich_cli_m8b` (1)**
- `nullwake-research`: `m7a_foundation` (8), `m7c_hypotheses_and_locking` (3), `m7d_partitions_and_manifests` (5), **`m8b_group_constraints` (1)**
- `nullwake-sim`: unittests (48), `case001_preservation` (3), `gates_*` (485)
- `nullwake-voynich`: `m7b_voynich_evidence` (7), `m7c_statistical_baselines` (3), `m7d_held_out_verification` (10), **`m8b_corpus_and_evaluation` (3)**

### Protected CASE-001 Files (Before = After Across Both Runs)

Private archival CASE-001 preservation invariants were verified unchanged in the authoritative development repository; internal artifact paths and digests are omitted from this public distribution. M7B/M7C/M7D/M8A digests also remained unchanged.

### Crate Dependency Isolation (`cargo tree --depth 1`)

`nullwake-research` and `nullwake-voynich` depend strictly on domain-neutral crates (`hex`, `serde`, `serde_json`, `sha2`, `thiserror`, `toml`, dev `tempfile`) with **zero dependency on `nullwake-sim`**.

---

## 9. Known Limitations

1. Held-out currently contains 1 complete Biological quire (`Q13`, 20 folios); quire-level bootstrap variance inside Held-Out is reported as insufficient (`unit_count = 1`) unless expanded or grouped at folio/bifolium level.
2. Currier-D'Imperio `W-CD2A` covers 52/80 folios (`Q1, Q6, Q13`); comparisons in `Q11, Q17, Q19` rely solely on EVA witnesses (`ZL3b-n`, `IT2a-n`).
3. Line-position TVD uses confirmed boundary tokens; lines starting or ending with uncertain tokens (`?`, `[...]`, `,` under conservative profile) are counted in `excluded_uncertain_edge_lines`.
4. M8B computes descriptive observables and intervals only; no `H1`/`H2`/`H3` generators or medieval prose controls are implemented yet.

---

## 10. M8C Prerequisites

1. Explicit authorization to commit M8B and begin **M8C**.
2. Confirmed concrete parameters for candidate generators (`H1a` Andy Funke rotating-wheel family, `H1b` grille-table, `H1c` self-citation, `H2a` Naibbe-family verbose cipher + public-domain medieval Latin/Italian control texts, and `N0`/`N1` empirical Markov nulls).
3. Strict complexity budgets and directional predictions locked in `PredictionsLocked` (`ConfirmatoryHeldOut`) **before** any generator scoring against `HeldOut` (`Q13`).
