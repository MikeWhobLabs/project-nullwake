# ADR-0017: Evidence provenance and epistemic boundaries (M6A)

**Status:** Accepted  
**Date:** 2026-11-20  
**Depends on:** ADR-0002 (determinism), ADR-0016 (M5E baseline)  
**Baseline:** `e000cf3` (M5E)

## Context

Nullwake has a deterministic simulation stack (M0–M5E). Forensic reconstruction needs a separate, auditable evidence layer that preserves origin, meaning, uncertainty, dependencies, and revision history — without treating reported claims as established facts or mutating physics.

Crate-root `provenance::Provenance` annotates *simulation parameter* provenance. M6A introduces a distinct evidence-catalog domain under `nullwake_sim::evidence`.

## Decision

### Evidence-domain architecture

Four layers, deliberately non-collapsing:

| Layer | Role |
|---|---|
| Source | Where information originated |
| Evidence record | What was documented, observed, or reported |
| Claim | Structured proposition supported/disputed/unresolved |
| Interpretation | Explicitly attributed analytical conclusion |

A source making a claim does not establish truth. An interpretation must not silently become a direct observation.

Modules: `source`, `record`, `claim`, `epistemic`, `time`, `space`, `unknown`, `provenance`, `conflict`, `independence`, `catalog`, `validation`, `fixture`.

### Source and claim identity

Stable IDs; schema version `1.0.0` for source, evidence, claim, provenance edge, and catalog. Digests are SHA-256 over deterministic JSON with embedded digest fields cleared before hashing (same integrity pattern as thermal/decision manifests).

Source categories describe origin/nature only — never automatic credibility.

### Epistemic classifications

`direct_recorded_observation`, `reported_secondhand`, `measurement`, `derived_calculation`, `interpretation`, `hypothetical_assumption`, `unknown`.

Not always mutually exclusive in reality. Categories are **labels**, not credibility scores and not a total order of truthfulness. Measurements are not automatically more truthful than witness reports; derived conclusions are not automatically stronger than their sources.

**Directive 027 correction:** removed `establishment_rank` (inappropriate universal hierarchy). Replaced with an explicit denylist `requires_reviewed_transition` / `validate_transition`: forbidden silent reclassifications (e.g. hypothesis → observation, report → measurement/observation, unknown → positive class) require a non-empty justification via `EpistemicTransition`. Lateral moves not on the denylist do not invent a truth ranking.

### Unknown versus negative evidence

`FieldPresence` distinguishes known, approximate, explicitly absent, not recorded, source unavailable, negative observation (requires observational context), contradictory, not applicable, and unknown.

**Missing evidence must not become evidence of absence.** Documentary gaps ≠ unsuccessful searches with recorded process.

### Temporal and spatial uncertainty

Temporal: exact, bounded interval, before/after event, approximate, unspecified, unknown — with reference-frame metadata. Recording time is never substituted for event time. Simulation clock ≠ historical wall clock.

Spatial: exact, bounded region, approximate, named unresolved, unknown — with CRS/units. No silent projection into Nullwake Cartesian.

### Provenance relationships

Directed edges: `derived_from`, `quotes`, `transcribes`, `summarizes`, `supports`, `disputes`, `corrects`, `supersedes`, `depends_on`.

Derivation subset forms a DAG (cycles rejected). Support/dispute are non-derivation. Superseded/corrected originals are retained.

### Source independence

Default when lineage is insufficient: `unknown`, never `independent`. Differing source IDs alone do not establish independence. Secondary summaries quoting one witness are dependent.

### Conservative conflict detection

Comparable contradictions only when structured fields align: subject+context, exclusive categorical mismatch, non-overlapping measurement uncertainty under matching units + structured `measurement_conditions` + compatible time/location, mutually exclusive temporal bounds, boolean presence clash on identical scope.

**Directive 027:** `freeform_notes` are never interpreted as comparison context. Different event times do not automatically contradict. Asymmetric structured conditions/location → `insufficient_context`. Differing structured conditions → `not_comparable`. Overlapping uncertainty → compatible. No winners. No confidence scores.

### Revision preservation

Append-only corrections: original identity + digest retained; corrected record links via `corrects` + reason + revision metadata.

### Integrity versus authenticity

Catalog digests establish content integrity against a known digest. They do **not** establish authenticity, authorship, or credibility. M6A synthetic catalogs have no authenticated trust root unless an external process sets `trust_root`.

### Simulation isolation

Evidence catalog mutations must not alter agent positions, environment, terrain, thermal state, resources, sim time, or physical hashes. Association of evidence digests with reconstruction configs is deferred and must be explicit/versioned.

### Future evidence-to-parameter binding (not implemented)

Any future binding must preserve: source evidence, interpretation/transformation, assumptions, units, uncertainty, and versioned model choices. An uncertain historical statement must not silently become an exact simulator parameter.

## Consequences

- CLI: `nullwake evidence …` for catalog ops; physics commands unchanged.
- Synthetic fixture `CASE-SYN-001` only — no historical Dyatlov ingestion.
- M6B must not begin without an explicit directive.
