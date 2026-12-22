# Project Nullwake

**A reproducible computational research framework for investigating competing hypotheses through simulation, evidence provenance, and deterministic experimentation.**

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE)

Project Nullwake is a **general-purpose computational research framework** designed to evaluate competing explanations without manufacturing certainty. Reproducing observed measurements from a simulation or generative model never constitutes proof that the simulated mechanism caused the original historical observations.

---

## Core Capabilities

- **Evidence ingestion and provenance:** Content-addressed artifact storage, cryptographic digest verification, explicit source/transcription lineage tracking, and non-destructive raw byte preservation.
- **Explicit uncertainty accounting:** Separate epistemic classification for direct observations, normalization-dependent counts, ambiguous/illegible spans, and unresolved metadata rather than collapsing unknowns.
- **Registered hypotheses and predictions:** Forward-only lifecycle DAG (`Draft` → `Registered` → `PredictionsLocked`) preventing silent post-hoc edits to hypothesis criteria or predictions.
- **Deterministic simulation and analytical experiments:** Fixed-step seeded physics/agent kernels (`nullwake-sim`) and deterministic manuscript corpus generators (`nullwake-voynich`).
- **Development, validation, and held-out partitioning:** Group-aware (`folio`, `bifolium`, `quire`, `section`, `scribal_hand`, `currier_language`) disjoint partition enforcement verified against corpus metadata.
- **Comparative generative modeling:** Uniform multi-metric evaluation across simple mechanical generators, i.i.d./shuffled null baselines, statistical Markov controls, and reversible ciphers.
- **Content-addressed research artifacts:** Key-sorted canonical JSON SHA-256 digests (`package_digest`, `lock_digest`, `partition_digest`, `report_digest`, `deterministic_digest`) invariant to volatile execution timestamps.
- **Independent experiment verification:** Full re-execution checks (`verify-held-out`, `verify-comparative`, `verify-m8e-eval`) that recompute all metrics from inputs rather than trusting self-reported hashes.

---

## Research Cases

### CASE-002: Voynich Manuscript Investigation *(First Public Research Case)*

`cases/CASE-002-VOYNICH/` applies Nullwake's statistical and comparative pipeline to the Voynich Manuscript (Yale Beinecke MS 408) using `CC0 1.0` EVA transcriptions (`ZL3b`, `IT2a`, `VT0e` derivative control, `CD2a`). Among its competing hypothesis families, `M8A–M8E` evaluates a compact astronomical/mechanical rotating-wheel text-generation hypothesis proposed by **Andy Funke** (see `NOTICE`) alongside statistical null models and a reversible Latin cipher baseline.

- Exploratory findings through M8D.1 (`M8D1-C1-A125-BPER4`), **M9B** (faithful Greshko 2025 Naibbe cipher + zero-PRNG wheel-scheduled `H3` hybrids), and **M9A** (36-device 3-tier Chord-Wheel enumeration) are documented in `docs/milestones/`. All evaluations on `M8B Q13` remain **exploratory** (`Inconclusive`):
  - **M9B:** Verified against Greshko's published `endofpaper.txt` and `gallic_naibbe.txt` vectors (`m9_public_verification.rs`). Replacing Voynich-B-tuned Naibbe tables with strictly Dev-fitted tables incurs a `+43,984 ppm` `Q13` discrepancy penalty (no additive causal decomposition claimed); within the tested Pliny NH 20 configs and 10 M8C metrics, zero-PRNG wheel scheduling matches stochastic Naibbe closely while remaining 100% lossless. A `197 B` zero-PRNG keyed volvelle cipher (`H3-C`) recovers `3,500/3,500` words and scores `272,815` on `Q13` (vs `M8D1-C1` `290,570`).
  - **M9A:** Scoped to the stateless `ChordWheelSpec` grammar (no swappable cards, history-dependent outputs, or multi-cutout word concatenation), 1-DOF (`<= 64` types) and 2-DOF (`<= 176` types) chord wheels cannot reach Voynichese `TTR@1991`; 3-DOF windowed chord-volvelles clear the ceiling (`699–955` types) but overshoot `adj_edit1` (`22%–44%`).
- **Scientific scope:** Existing exploratory results establish **neither** a manuscript decipherment **nor** proof of hoax/fabricated authorship. Independent held-out evaluation (`M8E-B`) has not yet been executed.

### CASE-001: Dyatlov Pass Physical Simulation Methodology *(Archival Overview)*

Project Nullwake originated as a headless physical-reconstruction engine for **CASE-001 (Dyatlov Pass)**—building deterministic flat-terrain navigation, thermal heat-transfer, environmental fields, agent policy observation, and evidence-to-hypothesis compatibility primitives (`crates/nullwake-sim/`). Because raw historical archival scans and working investigative records include third-party materials without public redistribution clearance, raw CASE-001 evidence and seal snapshots are retained privately in MikeWhob Labs LLC's archival workspace, while `nullwake-sim` demonstrates all simulation and ingest mechanics publicly through synthetic fixtures (`configs/examples/`, `evidence/`).

---

## Getting Started

### Prerequisites

- **Rust toolchain:** `rustc >= 1.96.0`, `cargo >= 1.96.0` (Edition 2021).

### Build & Test

```bash
cargo build --workspace --locked
cargo test --workspace --locked
```

*(Note: Pliny Book 20 control tests gated behind `--features pliny-external-control` require clearing or reconstructing the external PerseusDL control file per `DATA_PROVENANCE.md`.)*

---

## Architecture Overview

```text
crates/
├── nullwake-research/   # Domain-neutral case manifests, hypothesis registry, locks, partitions
├── nullwake-voynich/    # CASE-002 ingestion, normalization, metrics, bootstrap, M8C-M8E evaluation
├── nullwake-sim/        # Deterministic thermal/terrain/agent simulation & domain-neutral ingest
└── nullwake/            # Unified CLI binary (Apache-2.0)
cases/
└── CASE-002-VOYNICH/    # Public CC0 EVA excerpts, catalogs, hypotheses, M8E exposure inventory & synthetic fixture
configs/examples/        # Synthetic M1-M3B simulation TOML scenarios
docs/                    # ADRs (0001-0021), architecture, schemas, and M0-M8E milestone records
```

- `nullwake-research` and `nullwake-voynich` have **zero dependency** on `nullwake-sim`.

---

## CLI Examples & Reproducibility Walkthrough

### 1. Deterministic Physical Simulation (`nullwake-sim`)

```bash
cargo run -p nullwake -- validate --config configs/examples/synthetic_agent_walk.toml
cargo run -p nullwake -- run --config configs/examples/synthetic_agent_walk.toml --output runs/demo-walk
cargo run -p nullwake -- replay --config runs/demo-walk/config.toml --output runs/demo-walk-replay
cargo run -p nullwake -- compare --left runs/demo-walk/result.json --right runs/demo-walk-replay/result.json
```

### 2. Multi-Case & Voynich Research Workflow (`nullwake-research` + `nullwake-voynich`)

```bash
# List & inspect registered public cases
cargo run -p nullwake -- case list --cases-dir cases
cargo run -p nullwake -- case inspect --case CASE-002-VOYNICH --cases-dir cases

# Inspect CC0 sources, witnesses, and run corpus integrity checks
cargo run -p nullwake -- voynich list-sources --case-dir cases/CASE-002-VOYNICH
cargo run -p nullwake -- voynich validate-corpus --case-dir cases/CASE-002-VOYNICH

# Verify held-out M8E exposure exclusions and protocol binding on the non-historical synthetic fixture
cargo run -p nullwake -- voynich check-m8e-corpus \
  --catalog cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/corpus_catalog_synth_v1.json \
  --partition cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/part_synth_6f_3q_v1.json \
  --exposure-inventory cases/CASE-002-VOYNICH/m8e_evaluator_package/evidence_exposure_inventory.json \
  --primary-witness W-SYNTH-P1 \
  --allow-synthetic-fixture
```

*(Full held-out `M8E-A` evaluation requires `frozen_model_package.json`, which is excluded from `v0.1.0` pending PerseusDL Pliny Book 20 redistribution clearance — see `DATA_PROVENANCE.md` and `M8E_EVALUATOR_INSTRUCTIONS.md`.)*

---

## Research Methodology & Current Limitations

1. **Pre-commitment before observation:** Hypotheses (`H1`, `H2`, `H3`) and locked experiment protocols record canonical SHA-256 digests prior to held-out execution.
2. **Witness lineage discipline:** Independent primary transcriptions (`W-ZL3B`, `W-IT2A`) are never pooled with derivative sensitivity controls (`W-VT0E`) to inflate sample counts.
3. **Correlated manuscript data:** Tokens inside a folio or quire are non-independent; cluster bootstrap intervals warn explicitly when quire cluster counts are small (`k < 6`).
4. **Known `v0.2.0` limitations:**
   - Pliny Book 20 Latin plaintext and `frozen_model_package.json` (`17f535f7af9bc8f4fa1b4965621882d00aa58355bd51ee4d124a6e76c7b412f8`) are excluded pending legal clearance of PerseusDL `CC BY-SA 4.0` upstream terms (`DATA_PROVENANCE.md` documents the two-command local reconstruction workflow).
   - Published Greshko (2025) Naibbe tables (`naibbe_tables_greshko_2025.csv`, Modified MIT) carry Voynich-B prior exposure (`external_voynich_b_prior_exposure = true`).
   - Representation byte audits (`163 B`–`197 B` / `2,087 B`) are canonical description sizes, not formal Minimum Description Length scores.
   - Zero-PRNG execution does **not** mean zero external information (Dev-fitted tables/rings and Pliny plaintext inputs remain explicit external dependencies).

---

## License & Attribution

- Software & documentation: **Apache License 2.0** (`LICENSE`, `NOTICE`, MikeWhob Labs LLC).
- Third-party crates & datasets: `THIRD_PARTY_NOTICES.md` and `DATA_PROVENANCE.md`.
- Research hypothesis credit: **Andy Funke** for proposing the astronomical/mechanical rotating-wheel generation hypothesis investigated in `CASE-002`.
