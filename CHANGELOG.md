# Changelog

All notable changes to the public distribution of Project Nullwake are documented in this file.

## [0.1.1] - 2026-12-22

### Added
- `nullwake voynich build-m8e-package` CLI subcommand to deterministically reconstruct `frozen_model_package.json` from the M8B Development corpus + verified external Pliny Book 20 control, with `--expected-package-digest` verification and `--overwrite` guard (`crates/nullwake/src/main.rs`).
- Standalone stdlib-only Python helper `scripts/reconstruct_pliny_control.py` (`--fetch` or `--xml-file`, `--out`, `--overwrite`) pinning PerseusDL commit `669d3657637ee44fb0aed2c37dd0f95c2b062193` and verifying upstream XML + output SHA-256 digests.
- Non-Pliny CLI ergonomics tests (`crates/nullwake/tests/voynich_cli_m8e_ergonomics.rs`) runnable in default public CI, plus an end-to-end `build-m8e-package` digest test inside `crates/nullwake/tests/voynich_cli_m8e.rs` (gated behind `pliny-external-control`).
- Updated `DATA_PROVENANCE.md` and `M8E_EVALUATOR_INSTRUCTIONS.md` with the two-command M8E-A reconstruction workflow.

### Versioning Note
- Only the `nullwake` CLI crate is bumped to `0.1.1`. Library crates (`nullwake-sim`, `nullwake-research`, `nullwake-voynich`) remain at `0.1.0` so locked `ENGINE_VERSION` / `CARGO_PKG_VERSION` research digests are preserved unchanged.

### Known Distribution Exclusions in `0.1.1`
- `pliny_nh20_latin_excerpt.txt` and `frozen_model_package.json` remain excluded pending PerseusDL `CC BY-SA 4.0` / TEI compliance review.
- `M8E-B` independent evaluation remains unexecuted.

## [0.1.0] - 2026-12-16

### Added
- Initial Apache-2.0 open-source release under MikeWhob Labs LLC (`MikeWhobLabs/project-nullwake`), exported cleanly from private archive commit `ae6b4264c37afcacf17fd8a5cf4d7bc23925fc76`.
- Multi-case research foundation (`crates/nullwake-research/`): `CaseId`, `CaseManifest`, `HypothesisRegistry`, `LockedExperimentDefinition`, group-aware `PartitionManifest`, and `ExperimentReproducibilityManifest`.
- Deterministic simulation and synthetic ingest/hypothesis engine (`crates/nullwake-sim/`): headless fixed-step terrain/thermal/agent simulation and synthetic provenance tests (private CASE-001 archival modules and JPG scans excluded).
- CASE-002 Voynich Manuscript research crate (`crates/nullwake-voynich/`): IVTFF 2.0 ingestion, `CC0` transcription lineage tracking (`ZL3b`, `IT2a`, `VT0e`, `CD2a`), conservative normalization, baselines, comparative generative baselines (`M8C–M8D.1`), and M8E-A exposure exclusion + eligibility + protocol binding infrastructure.
- Governance & reproducibility files: `LICENSE`, `NOTICE`, `THIRD_PARTY_NOTICES.md`, `DATA_PROVENANCE.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md`, `CITATION.cff`, `ROADMAP.md`, `.github/workflows/ci.yml`, and `docs/releases/SOURCE_PROVENANCE_MANIFEST.json`.

### Known Distribution Exclusions in `0.1.0`
- `cases/CASE-001-DYATLOV/` and CASE-001 historical CLI handlers/tests are retained privately due to uncleared third-party JPEG scans and operational review logs.
- `pliny_nh20_latin_excerpt.txt` and `frozen_model_package.json` are excluded pending license clearance of PerseusDL `CC BY-SA 4.0` XML extraction; related Pliny integration tests are gated behind `--features pliny-external-control`.
