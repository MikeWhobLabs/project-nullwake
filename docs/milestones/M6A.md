# M6A — Evidence Provenance and Epistemic Boundaries

**Status:** Complete (Directive 027 audited and locked)  
**Baseline:** `e000cf3` (M5E)  
**ADR:** ADR-0017

## In scope

Versioned sources, evidence records, claims, epistemic classes, temporal/spatial uncertainty, unknown/missing/negative distinctions, provenance graph, conservative conflict detection, independence checks, append-only revisions, catalog digests, CLI, synthetic CASE-SYN-001, experiments 001–020.

## Out of scope

Historical Dyatlov ingestion, web crawling, LLM interpretation, credibility scoring, Bayesian/Monte Carlo, hypothesis ranking, physiology, new physics, evidence→parameter binding, M6B.

## Validation

`docs/validation/m6a-validation-report.md`  
`cargo test -p nullwake-sim --test gates_m6a`
