# Changelog

All notable changes to the public distribution of Project Nullwake are documented in this file.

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
