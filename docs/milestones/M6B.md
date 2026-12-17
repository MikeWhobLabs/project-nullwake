# M6B — Quantitative Uncertainty and Dependency Models

**Status:** Implemented (uncommitted until requested)  
**Baseline:** `aec5247` (M6A)  
**ADR:** ADR-0018

## In scope

Intervals, explicit distributions (uniform/triangular/normal/discrete), epistemic/aleatory labels, dependencies, constraints, deterministic transforms, CASE-SYN-001-U, experiments 001–022.

## Out of scope

Monte Carlo, evidence→parameter binding, historical ingestion, M6C.

## Validation

`docs/validation/m6b-validation-report.md` · `cargo test -p nullwake-sim --test gates_m6b`
