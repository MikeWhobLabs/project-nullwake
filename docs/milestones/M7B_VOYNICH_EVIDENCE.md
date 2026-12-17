# M7B: Voynich Evidence and Transcription Provenance

**Milestone:** M7B  
**Prior Milestone Commit (M7A):** `c9bb7474f6146c68f402975c506ecedede5780fc` (`feat(nullwake): establish multi-case research foundation (M7A)`)  
**M7B State:** Uncommitted local implementation and verification (not committed or pushed)  
**Scope:** CASE-002 (`CASE-002-VOYNICH`) evidence domain crate (`crates/nullwake-voynich`), small six-folio multi-witness corpus, strict IVTFF 2.0 parsing, versioned deterministic normalization, and minimal additive `nullwake voynich` CLI commands. No M7C+ statistical analysis, hypothesis evaluation, held-out splits, or mechanical generators are implemented.

---

## 1. Architecture

`crates/nullwake-voynich` owns Voynich manuscript representations, source/witness provenance, IVTFF 2.0 parsing, deterministic normalization, and corpus integrity checks. It depends **only** on `nullwake-research` (plus `serde`, `serde_json`, `thiserror`) and has **zero** dependency on `nullwake-sim`. No existing `nullwake-sim` code was extracted or refactored during M7B.

Key design separation:
- **Physical Manuscript Reference vs. Transliteration Sources:** Yale Beinecke MS 408 is registered as the primary facsimile reference (`SRC-BEINECKE-MS408`), distinct from digital transcription excerpts.
- **Alphabet vs. Format vs. Witness Independence:** `TranscriptionAlphabet` (`eva`, `eva_basic`, `currier`, `fsg`, `v101`), `TranscriptionFileFormat` (`ivtff20`, `ivtff17`, `plain_text`), and `TranscriptionLineage` (`independent_primary`, `derived_from_single_witness`, `composite_multi_parent`, `unknown`) are modeled as orthogonal fields. Two files sharing IVTFF 2.0 and `EvaT` (`W-IT2A` and `W-VT0E`) are explicitly prevented from being treated as independent witnesses.
- **Immutable Raw Bytes vs. Versioned Normalized Views:** Original excerpt bytes under `cases/CASE-002-VOYNICH/sources/raw/` are verified by SHA-256 and never rewritten; normalized documents are emitted separately under `runs/CASE-002-VOYNICH/normalized/` (or a specified `--output` path) stamped with `profile_id`, `profile_version`, `profile_digest`, `source_raw_sha256`, and `output_digest`.

---

## 2. Data Models (`crates/nullwake-voynich/src/`)

| Module | Primary Types & Functions | Purpose |
|---|---|---|
| `error.rs` | `VoynichError`, `Result` | Explicit validation, parse, `UnsupportedSymbol`, integrity, provenance, and normalization errors |
| `folio.rs` | `FolioId`, `ManuscriptSection`, `FolioMetadata` | Validated folio IDs (`f1r`, `f75r`, etc.) and section/quire/Currier/Davis metadata marked explicitly as interpretive |
| `source.rs` | `SourceArtifact`, `SourceKind`, `LicenseStatus`, `verify_local_file` | URL, maintainer, retrieval UTC, revision, license, local SHA-256, and upstream full-file SHA-256 |
| `witness.rs` | `TranscriptionAlphabet`, `TranscriptionFileFormat`, `WitnessIndependenceKind`, `TranscriptionLineage`, `TranscriptionWitness`, `assess_witness_pair_independence` | Separates alphabet, format, and DAG lineage; detects cycles and shared primary ancestors |
| `uncertainty.rs` | `UncertaintyMarkerKind`, `UncertaintySpan` | Explicit spans for `?`, `[alt:alt]`, `,`, `@nnn;`, `{...}`, `<!...>`, and `<->` / `<~>` |
| `ivtff.rs` | `parse_ivtff_20`, `ParsedIvtffDocument`, `RawWitnessLine` | Strict, non-repairing IVTFF 2.0 parser rejecting missing headers, duplicate loci, or mismatched folios |
| `normalize.rs` | `NormalizationProfile`, `NormalizationTransform`, `NormalizedWitnessDocument`, `normalize_witness_bytes` | Versioned deterministic normalization with strict symbol validation (`eva_conservative_v1`, `eva_split_uncertain_space_v1`, `currier_conservative_v1`) |
| `corpus.rs` | `VoynichCorpusCatalog`, `CorpusValidationReport`, `CoverageDifference`, `validate_corpus_on_disk` | Full disk/hash/IVTFF/profile/lineage validation and cross-witness coverage-difference reporting |

---

## 3. Source Inventory (`cases/CASE-002-VOYNICH/corpus_catalog.json`)

**Corpus ID:** `VOYNICH-M7B-PILOT-6F` (`catalog_digest = 9f498f46233878413603a20d4d2fdc6bfe395bb004230ed3124777444ff32888`, file SHA-256 `daae38bf139c0dcdc354e7b2b4d96a1b54aacc3fe7356d27441763f7b8dcb62a`)  
**Selected 6-Folio Scope:** `f1r` (`text_only`), `f1v`, `f2r`, `f2v` (`herbal`), `f75r` (`biological`), `f76r` (`text_only`)

| Source ID | Witness ID | Alphabet / Format | Lineage | Publisher / Maintainer & Revision | License | Upstream Full File SHA-256 | Local Excerpt Path & SHA-256 |
|---|---|---|---|---|---|---|---|
| `SRC-BEINECKE-MS408` | — | Primary facsimile reference | — | Yale University Beinecke Library (catalog `2002046`, URL `https://collections.library.yale.edu/catalog/2002046`) | Public Domain | — (external catalog reference) | — (not mirrored locally) |
| `SRC-VOYNICHNU-ZL3B` | `W-ZL3B` | `Eva` (`Eva-`) / `Ivtff20` | `IndependentPrimary` (Zandbergen & Landini) | René Zandbergen / voynich.nu (`ZL3b-n.txt`, v3b `13/05/2025`, `Last-Modified: Thu, 05 Jun 2025 00:03:05 GMT`, retrieved `2026-12-16`) | CC0 1.0 (`voynich.nu/roadmap.html#cop`) | `bf5b6d4ac1e3a51b1847a9c388318d609020441ccd56984c901c32b09beccafc` | `sources/raw/ZL3b-n_excerpt_m7b.ivtff.txt` (`631c78d71353f630f305dd8bdce349c72aa9278d0ca5d1580251bacbcce539c0`) |
| `SRC-VOYNICHNU-IT2A` | `W-IT2A` | `EvaBasic` (`EvaT`) / `Ivtff20` | `IndependentPrimary` (Takeshi Takahashi 1999) | René Zandbergen / voynich.nu (`IT2a-n.txt`, IVTFF v2a `02/02/2023` mod `25/06/2025`, `Last-Modified: Wed, 25 Jun 2025 07:09:22 GMT`, retrieved `2026-12-16`) | CC0 1.0 | `7f27a8b0feed8f6de0a99900df6bf912dd1d295c38e5f830bac8b41c3f536fb5` | `sources/raw/IT2a-n_excerpt_m7b.ivtff.txt` (`59f20b272a8e3900ca8a80dad345dbb01666a937f0510d1ee204a77b72543400`) |
| `SRC-VOYNICHNU-VT0E` | `W-VT0E` | `EvaBasic` (`EvaT`) / `Ivtff20` | `DerivedFromSingleWitness` (parent: `W-IT2A`, shared Takahashi 1999 source) | René Zandbergen / voynich.nu (`VT0e-n.txt`, IVTFF v0e via voynichese.com, `Last-Modified: Wed, 25 Jun 2025 07:09:41 GMT`, retrieved `2026-12-16`) | CC0 1.0 | `e13ba5e073cae54722bc095db8eb9a1aa9c7105f45a70f66a0aad236077f2426` | `sources/raw/VT0e-n_excerpt_m7b.ivtff.txt` (`4252a9baa5c592cb0eb199083d93c147d4a150b7d1484a9ce07fc047d2c00cab`) |
| `SRC-VOYNICHNU-CD2A` | `W-CD2A` | `Currier` (`Curr`) / `Ivtff20` | `IndependentPrimary` (Prescott Currier 1976) | René Zandbergen / voynich.nu (`CD2a-n.txt`, IVTFF v2a `02/02/2023`, `Last-Modified: Sat, 04 Nov 2023 02:02:13 GMT`, retrieved `2026-12-16`) | CC0 1.0 | `edc18e6de699c50d575925d4f469685ccbbe22c9755b9b8a3b002f83253cbde5` | `sources/raw/CD2a-n_excerpt_m7b.ivtff.txt` (`06992a43d8897b4cc100eb3d8d10a8f48730c08632590931749a3542eaafb28a`) |

---

## 4. Provenance Limitations

1. **Six-Folio Excerpts Only:** Local files under `sources/raw/` are verbatim 6-folio excerpts (`f1r`, `f1v`, `f2r`, `f2v`, `f75r`, `f76r`) extracted with LF (`\n`) line endings; full upstream files are not committed, though their exact full-file SHA-256 hashes at retrieval time are recorded.
2. **No Local Facsimile Scan Verification:** `SRC-BEINECKE-MS408` is a URL catalog reference only; individual glyph readings have not been audited against downloaded Beinecke TIFF/JPEG scans in M7B.
3. **Historical Intermediaries & Reformatting:** All four witness excerpts were converted into IVTFF 2.0 by `voynich.nu`. `CD2a-n` underwent legacy punchcard -> `voynich.orig` -> IVTFF 2.0 locus harmonization; `IT2a-n` and `VT0e-n` are two downstream distributions of Takeshi Takahashi's 1999 transcription (explicitly modeled as `Dependent` in `assess_witness_pair_independence`).
4. **Interpretive Folio Metadata:** IVTFF page-header variables (`$I` section, `$L` Currier language A/B, `$H` Davis hand) reflect scholarly classifications rather than direct physical facts and are explicitly labeled as interpretive in `FolioMetadata`.
5. **Cross-Witness Coverage Differences:** `W-ZL3B`, `W-IT2A`, `W-VT0E`, and `W-CD2A` disagree on line counts for `f2r` (15 vs 13), `f2v` (8 vs 7), and `f75r` (53 vs 46). `validate_corpus_on_disk` preserves and reports these differences explicitly instead of aligning or dropping lines.
6. **No External Trust Root:** Content digests prove local byte integrity only.

---

## 5. Normalization Rules

Three deterministic, digest-addressed profiles are registered:

1. `norm-eva-conservative-v1` (targets `Eva`, `EvaBasic`):
   - Strips `<%>\` / `<$>` paragraph boundary tags (recording `had_paragraph_start` / `had_paragraph_end` booleans on `NormalizedLine`) and `<!...>` inline editorial comments (recording them in `uncertainty_spans`).
   - Replaces drawing/physical interruptions (`<->`, `<~>`) with `.` token separators while recording them in `uncertainty_spans`.
   - **Preserves** `[alt:alt]` alternative readings, `?` uncertain glyphs, `,` uncertain word boundaries (kept distinct from `.` token delimiters), `{...}` ligature clusters, and `@nnn;` high-ASCII codes without collapsing ambiguities.
   - Strictly validates all glyph characters against `"abcdefghijklmnopqrstuvwxyz'"` (including nested `{...}` and `@nnn;` inside `[...]`), failing with `VoynichError::UnsupportedSymbol` on any unrecognized symbol.
2. `norm-eva-split-uncertain-space-v1` (targets `Eva`, `EvaBasic`):
   - Identical to `norm-eva-conservative-v1` except `PromoteUncertainWordBoundaryToSeparator` treats `,` as `.`, producing a distinct `profile_digest` and distinct token segmentation for sensitivity comparisons in M7C+.
3. `norm-currier-conservative-v1` (targets `Currier`):
   - Conservative normalization preserving `?` and `,`, strictly validating Currier symbols `"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"`.

---

## 6. Test Results & Verification

### Workspace Test Runs (`cargo test --workspace`)

Executed **twice consecutively** after all M7B edits (`gates_m3b_http.rs` remains feature-gated behind `live-inference`):

- **Run #1:** **563 passed, 0 failed, 0 ignored**
- **Run #2:** **563 passed, 0 failed, 0 ignored**

| Suite | Passed | Failed | Ignored | Scope |
|---|---:|---:|---:|---|
| `nullwake-voynich` (`tests/m7b_voynich_evidence.rs`) | 7 | 0 | 0 | Deterministic normalization, profile sensitivity, uncertainty & folio/line preservation, unsupported symbols, malformed IVTFF, witness lineage, tamper detection, real 6-folio corpus validation |
| `nullwake` (`tests/voynich_cli_m7b.rs`) | 2 | 0 | 0 | `voynich list-sources`, `inspect-witness`, `validate-corpus`, `provenance`, `normalize`, plus M7A `case validate` preservation |
| `nullwake` (`tests/case_cli_m7a.rs` + `ingest_review_cli_batch.rs`) | 10 | 0 | 0 | M7A CLI + CASE-001 review batch gates |
| `nullwake-research` (`tests/m7a_foundation.rs`) | 8 | 0 | 0 | M7A foundation tests (including updated `CASE-002-VOYNICH/case_manifest.json` verification) |
| `nullwake-sim` (unit tests + `case001_preservation.rs` + `gates_*.rs`) | 536 | 0 | 0 | All existing simulation, M6A–M6E, and CASE-001 preservation tests |
| **Total (Run #1 & Run #2)** | **563** | **0** | **0** | Identical across both runs |

### Protected CASE-001 Artifact Verification (Before & After M7B Runs)

Private archival CASE-001 preservation invariants were verified unchanged in the authoritative development repository; internal artifact paths and digests are omitted from this public distribution.

---

## 7. Dependency Graph

Verified via `cargo tree -p nullwake-voynich` and `cargo tree --workspace --depth 1`:

```mermaid
flowchart LR
    CLI["nullwake (CLI)"] --> RES["nullwake-research"]
    CLI --> VOY["nullwake-voynich"]
    CLI --> SIM["nullwake-sim (CASE-001)"]
    VOY --> RES
    VOY -. "isolated: zero dependency" .- SIM
```

`nullwake-voynich` depends strictly on `nullwake-research`, `serde`, `serde_json`, `thiserror` (dev: `tempfile`), with **zero** direct or transitive dependency on `nullwake-sim`.

---

## 8. Known Risks

1. **Small Sample Bias (6 Folios):** The M7B corpus covers only 6 folios (`f1r`, `f1v`, `f2r`, `f2v`, `f75r`, `f76r`) across 3 sections (`text_only`, `herbal`, `biological`). M7C/M7D must expand folio coverage before drawing section-level or held-out statistical comparisons, without leaking development folios into held-out sets.
2. **IVTFF Sub-Locus / Non-Numeric Line Tags:** `parse_ivtff_20` currently requires integer line numbers (`<f1r.1,@P0>`). While all 666 lines in the 6-folio corpus use integer line numbers, circular/radial or label loci elsewhere in the manuscript (e.g., astronomical/cosmological folios) may use richer locus syntax and would require explicit parser support if added later.
3. **Cross-Alphabet Equivalence Mapping:** `W-ZL3B` (`Eva`), `W-IT2A` (`EvaBasic`), and `W-CD2A` (`Currier`) preserve distinct symbol alphabets; cross-witness token comparison in M7C must never silently equate Currier and EVA tokens without an explicit, versioned transcription-mapping table.

---

## 9. M7C Prerequisites

Before starting **M7C (Hypothesis registration and statistical baselines)**:
1. Review and authorize committing M7B changes (`crates/nullwake-voynich`, `cases/CASE-002-VOYNICH/`, `crates/nullwake`, `docs/milestones/M7B_VOYNICH_EVIDENCE.md`).
2. Confirm whether M7C should expand the corpus to include explicit development vs. held-out folio sets (e.g., adding quires/sections from Astronomical/Pharmaceutical/Stars folios while keeping held-out folios untouched until M7D).
3. Approve registering the three competing hypothesis families (**H1** Mechanical/Algorithmic, **H2** Encoded Natural Language, **H3** Hybrid/Mixed) with explicit falsifiers and locked experiment specs, and selecting the minimal justified statistical baseline metrics separated into corpus-direct, transcription-sensitive, and interpretive tiers.
