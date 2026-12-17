# Spec assessment: planning DOCX vs kickoff directive

**Sources**
- `dyatlov_simulation_project_plan.docx` (Planning baseline v0.1, 18 Nov 2026)
- Cursor Kickoff Directive (this session)

**Method:** DOCX text was extracted via Python (`zipfile` + OOXML), because `pandoc` was not available on PATH. Content was read in full before implementation.

## Alignment

Both documents agree on headless-first design, deterministic seeded execution, environment-before-agents sequencing (M0→M7), synthetic fixtures before historical data, no graphics/game engine, no LLM-driven physiology, and explicit non-goals around proving a unique historical narrative.

## Material differences and resolutions

| Topic | DOCX | Kickoff | Resolution |
|---|---|---|---|
| M0 content | Catalog primary/secondary historical sources; held-out evidence set | Repo/schemas/docs/tests; do not fabricate historical datasets | **Schemas + provenance templates + synthetic-only fixtures.** Historical source catalog deferred until real sources are acquired. Documented as open M0 residual. |
| Directory layout | `/core`, `/environment`, `/agents`, … | Minimal Rust workspace | **Rust workspace** `nullwake-sim` + `nullwake` CLI. Domain folders reserved in docs; empty agent crates not created. |
| Time stepping | Mentions adaptive time steps | Fixed steps for M1 | **Fixed steps** for M1. Adaptive deferred (ADR-0003). |
| Spatial model | Georeferenced elevation grid + local coords | Configurable synthetic terrain | **Local flat grid** only. Georeferencing deferred to M6. |
| Event queue | Deterministic event queue | Explicit state evolution | **Clock + prescribed-field advance** for M1. Event queue deferred until agents/events need it. |
| Config format | YAML or TOML | Unspecified | **TOML** (ADR-0001). |
| Storage | Parquet/DuckDB proposed | Defer until needed | **JSON run bundles** for M1. Parquet/DuckDB deferred. |
| Checkpoint hashes | Required on reference runtime | Structured output comparison | **Both:** per-checkpoint and final state SHA-256 over canonical JSON. |

## Risks / scientifically questionable assumptions (called out, not implemented)

1. **Infrasound → collective panic** is explicitly flagged in the DOCX as unestablished. Correct: do not hard-code panic thresholds.
2. **Yeti / undocumented attacker** may be modeled as abstract external threat only with clear non-existence disclaimers — deferred to M7.
3. **Historical personification** risk: agent traits must remain evidence-backed or labeled experimental. No named Dyatlov agents in M0–M5.
4. **Cross-platform bitwise equality** is not promised; same-platform exact hashes are the M1 gate.

## Blockers

**None.** No architectural conflict prevents M0 or the M1 environment vertical slice.
