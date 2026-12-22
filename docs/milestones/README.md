# Milestone tracking

| Milestone | Title | Status |
|---|---|---|
| M0 | Project and evidence foundation | **Complete** (historical source catalog deferred; see residuals) |
| M1 | Deterministic environment engine | **Complete** (prescribed fields; no weather dynamics) |
| M2 | Single scripted human | **Complete** (sub-tick hardened) |
| M3A | Autonomous agent foundation | **Complete** (`89bd2f8`) |
| M3B | Pluggable intelligence / LLM policies | **Complete** |
| M4A | Multi-agent isolation & deterministic scheduling | **Complete** (`d2f806d`) |
| M4B | Peer perception & deterministic communication | **Complete** (`ef31075`) |
| M4C | Shared resources & physical contention | **Complete** (`8f872a8`) |
| M4D | Integrated causal experiments | **Complete** (`ec04565`) |
| M5A | Terrain geometry & coordinates | **Complete** (`1063e52`) |
| M5B | Spatial & temporal environmental fields | **Complete** (baseline locked `d792783`) |
| M5C | Terrain-aware movement & surface traversal | **Complete** (ADR-0014, `6e79786`) |
| M5D | Physical heat transfer & thermal-energy accounting | **Complete** (ADR-0015; Directive 023 lock) |
| M5E | Integrated environmental validation | **Complete** (ADR-0016; Directive 025 lock) |
| M6A | Evidence provenance & epistemic boundaries | **Complete** (ADR-0017; Directive 027 lock) |
| M6B | Quantitative uncertainty & dependency models | **Complete** (ADR-0018; Directive 029 lock `121a9c1`) |
| M6C | Reviewed parameter binding, ensembles, sensitivity | **Complete** (ADR-0019; Directive 031 lock) |
| M6D | Competing hypotheses / prediction contracts | **Complete** (ADR-0020; Directive 033 lock `efdae55`) |
| M6E | Historical source acquisition & ingestion | **Infrastructure locked** (ADR-0021); private archival pilot retained outside public release |
| M4 | Two interacting humans (umbrella) | M4A–M4D mechanisms; collisions/social deferred |
| M5 | Physical environment | M5A–M5E complete |
| M6 | Forensic evidence / reconstruction umbrella | M6A–M6E infra locked; CASE-001 historical acceptance pending |
| M7 | Hypothesis experiments | Not started |
| M9A | Chord-Wheel grammar & 36-device enumeration | **Complete (exploratory)** — [M9A_CHORD_WHEEL_ENUMERATION.md](M9A_CHORD_WHEEL_ENUMERATION.md) |
| M9B | Faithful Naibbe cipher & deterministic-wheel H3 hybrids | **Complete (exploratory)** — [M9B_NAIBBE_AND_HYBRID_EVALUATION.md](M9B_NAIBBE_AND_HYBRID_EVALUATION.md) |

## M0 residuals

- Acquisition of primary/secondary historical sources (no fabricated ledger entries).
- Held-out evidence set designation (blocked on real sources).
- Coordinate frame for georeferenced M6 terrain (schema placeholder only).

## M6A residuals

- Authenticated external trust root for real evidence (not synthetic).
- Observation-coverage / detection models.
- Temporal constraint solver; GIS ingestion; probabilistic corroboration.

## M6B residuals

- (Addressed in M6C) Evidence↔simulation parameter binding.

## M6C residuals

- Authenticated review trust roots.
- Truncated / conditional distributions (explicit families only; not silent).
- Broader allowlisted parameter set beyond synthetic expedition targets.
- Monte Carlo / ensemble execution.
- Truncated normal as explicit family; general joint distributions / copulas.
- Outward-rounded verified interval arithmetic.

## M6D residuals

- Authenticated external timestamp / review root for blinded preregistration.
- Broader allowlisted sim bindings via typed extractors only.

## M6E residuals (historical acceptance — AD/AE outstanding)

- Lawful acquisition of inspectable primary archival scans for CASE-001 (gate AD).
- Historical claims with exact original-language locators into those artifacts (gate AE).
- Human review of staged historical claims (none auto-approved; recorded ≠ authenticated).
- Optional external timestamping / authenticated review roots.
- Rights-cleared short excerpts with verified locators.
- Keep `pilot_complete=false` / `historical_acceptance_claimed=false` until the above close.

## M1 residuals (beyond vertical slice)

- Time-varying weather series (still synthetic).
- Non-flat synthetic terrain fixtures.
- Conservation/invariant tests for future dynamic models.
- Cross-platform tolerance policy (not needed while models are prescribed constants).
