# Runbook — Project Nullwake

## Stack

- Rust 1.96+ (workspace edition 2021)
- Crates: `nullwake-sim` (lib), `nullwake` (CLI)
- Config: TOML · Output: JSON
- No Python/DuckDB/GPU in current milestones

## Common commands

```bash
cargo build --workspace
cargo test --workspace
cargo run -p nullwake -- --help
cargo run -p nullwake -- run --config configs/examples/synthetic_flat_env.toml --seed 42 --output runs/local
cargo run -p nullwake -- run --config configs/examples/synthetic_agent_walk.toml --output runs/m2-walk
cargo run -p nullwake -- run --config configs/examples/m3a_exp001_autonomous_nav.toml --output runs/m3a-001
cargo run -p nullwake -- run --config configs/examples/m3b_exp001_mock_nav.toml --output runs/m3b-001
cargo run -p nullwake -- run --config configs/examples/m4a_exp001_independent_nav.toml --output runs/m4a-001
cargo run -p nullwake -- replay --config runs/m2-walk/config.toml --output runs/m2-walk-replay
cargo run -p nullwake -- compare --left runs/m2-walk/result.json --right runs/m2-walk-replay/result.json
cargo run -p nullwake -- benchmark --config configs/examples/synthetic_flat_env.toml --warmup 1 --iterations 5
cargo run -p nullwake -- benchmark --config configs/examples/synthetic_agent_walk.toml --warmup 1 --iterations 5
cargo run -p nullwake -- benchmark --config configs/examples/bench_m4a_agents_2.toml --warmup 1 --iterations 5
cargo run -p nullwake -- run --config configs/examples/m4d_factor_d.toml --output runs/m4d-d
cargo test -p nullwake-sim --test gates_m4d
cargo run -p nullwake -- benchmark --config configs/examples/m4d_factor_d.toml --warmup 1 --iterations 5
cargo run -p nullwake -- run --config configs/examples/m5a_exp002_inclined.toml --output runs/m5a-002
cargo test -p nullwake-sim --test gates_m5a
cargo test -p nullwake-sim --test gates_m6a
cargo test -p nullwake-sim --test gates_m6b
cargo test -p nullwake-sim --test gates_m6c
cargo run -p nullwake -- evidence write-fixture --output evidence/fixtures/CASE-SYN-001/catalog.json
cargo run -p nullwake -- evidence validate --catalog evidence/fixtures/CASE-SYN-001/catalog.json
cargo run -p nullwake -- uncertainty write-fixture --output evidence/fixtures/CASE-SYN-001-U/catalog.json
cargo run -p nullwake -- uncertainty validate --catalog evidence/fixtures/CASE-SYN-001-U/catalog.json
cargo run -p nullwake -- ensemble list-targets
cargo run -p nullwake -- ensemble validate-fixtures
cargo run -p nullwake -- ensemble run-demo-sweep --levels 5 --output runs/m6c-demo
cargo test -p nullwake-sim --test gates_m6d
cargo run -p nullwake -- hypothesis validate-fixtures
cargo run -p nullwake -- hypothesis compare-demo --output runs/m6d-demo
# Optional live local LLM (requires server + feature):
# cargo run -p nullwake --features live-inference -- run --config configs/examples/m3b_exp006_live_optional.toml --output runs/m3b-006
```

## Git

Pull-request workflow against `main`: run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace --locked` before proposing changes.

## Gotchas

- `remainder_seconds`: duration not divisible by step does **not** take a partial step.
- Seeds do not change M1/M2 physics outputs (`stochastic_models_active = false`).
- Action order at equal timestamps: `(script_index, action_id)`; later actions can interrupt.
- Mid-tick actions are resolved via sub-tick segmentation (see `docs/architecture/action-scheduling.md`).
- Out-of-bounds `walk_to` is rejected; state unchanged (no teleport).
- Movement numerics: micrometre quantization (`docs/architecture/numerical-precision.md`).
- In example TOML files, put root keys such as `assumptions` **before** `[table]` headers (serde/toml quirk).
- Do not invent historical evidence records under `evidence/`.
- `docs/spec-assessment.md` records initial architecture reconciliations.
- M3A: physical action completion ≠ policy observation ≠ `GoalSatisfied` declaration (ADR-0006).
- M3A/M3B replay: `run_with_decision_replay` checks structure/config; authenticated evidence needs `DecisionLogManifest`.
- Policies see only `AgentObservation` value fields — no hidden world references.
- M3B: inference pauses wall-clock only; sim time frozen (ADR-0007). Live HTTP needs `--features live-inference`.
- M3B failure: `on_failure = abort` or `fallback_no_action` (explicit, recorded). No silent action substitution.
- Fresh LLM inference is not assumed reproducible; recorded-decision replay is.
- M3B cancellation: `CancelFlag` is pre/post-request only; in-flight `ureq` is bounded by `timeout_ms`, not abortable mid-transfer.
- HTTP fault tests: `cargo test -p nullwake-sim --features live-inference --test gates_m3b_http`.
- M4A: ≤9 agents; decisions at equal T ordered by ascending `agent_id` (ADR-0008).
- M4A: same-T observations come from one `PreDecisionSnapshot` before any new proposals apply.
- M4A: `on_agent_policy_failure = abort_experiment | isolate_agent`.
- M4A: observations are self-only; no peer sensing/communication in this milestone.
- M4A gates: `cargo test -p nullwake-sim --test gates_m4a`.
- M4B: peer sensing + one-to-one messages; latency 0 = min 1s delay (send+1), not instant (ADR-0009).
- M4B: `CompareReport` separates physical hash vs config/decision/message digests.
- M4B: pending-at-end → `UndeliveredAtEnd` / `message_counts.undelivered_at_end`.
- M4B gates: `cargo test -p nullwake-sim --test gates_m4b`.
- M4B example: `configs/examples/m4b_exp004_info_transfer.toml`.
- M4C: shared `supply_cache` resources; agents request, world allocates (ADR-0010).
- M4C: conservation `initial = available + Σ allocations`; ID-order arbitration is artificial.
- M4C gates: `cargo test -p nullwake-sim --test gates_m4c`.
- M4C example: `configs/examples/m4c_exp002_contention.toml`.
- M4D: `cache_expedition` FSM composes send/walk/acquire; factorial cells `m4d_factor_{a,b,c,d}.toml` (ADR-0011).
- M4D: `CausalCompareReport` is descriptive (no p-values); interaction `(D−C)−(B−A)`.
- M4D gates: `cargo test -p nullwake-sim --test gates_m4d`.
- M4D locked; do not start physics/physiology/M4E without an explicit directive.
- M5A: local Cartesian coords + analytical/raster terrain sampling (ADR-0012); movement still planar.
- M5A gates: `cargo test -p nullwake-sim --test gates_m5a`.
- M5A examples: `configs/examples/m5a_exp001_analytical_flat.toml`, `m5a_exp002_inclined.toml`, `m5a_exp003_quadratic.toml`.
- M5A locked; terrain sampling does not drive movement until a later milestone.
- M5B: optional `[environment.weather]` fields (ADR-0013); descriptive only — no movement coupling.
- M5B gates: `cargo test -p nullwake-sim --test gates_m5b`.
- M5B examples: `configs/examples/m5b_exp001_constant.toml`, `m5b_exp002_affine.toml`.
- M5B locked; weather sampling uses integer Unix seconds (no fractional t).
- M5C: `simulation.movement_mode` = `legacy_planar` (default) | `terrain_surface` (ADR-0014).
- M5C gates: `cargo test -p nullwake-sim --test gates_m5c`.
- M5C examples: `configs/examples/m5c_exp001_flat_surface.toml`, `m5c_exp002_uphill.toml`, `m5c_exp004_contour.toml`, `m5c_exp006_raster.toml`.
- M5C complete (ADR-0014); integer-second ceil completion for terrain_surface.
- M5D: optional `[[thermal_objects]]` lumped passive objects (ADR-0015); not physiology.
- M5D gates: `cargo test -p nullwake-sim --test gates_m5d`.
- M5D example: `configs/examples/m5d_exp001_convective_cooling.toml`.
- M5D locked (Directive 023).
- M5E: integrated environmental validation (ADR-0016); weather samples half-open `[n,n+1)`.
- M5E gates: `cargo test -p nullwake-sim --test gates_m5e`.
- M5E example: `configs/examples/m5e_exp001_integrated_baseline.toml`.
- M5E locked (Directive 025).
- M6A: evidence catalog isolated from physics (ADR-0017); synthetic CASE-SYN-001 only.
- M6A gates: `cargo test -p nullwake-sim --test gates_m6a`.
- M6A CLI: `nullwake evidence …` (see `docs/architecture/evidence-cli.md`).
- M6A locked (Directive 027).
- M6B: uncertainty catalog isolated from evidence content and physics (ADR-0018).
- M6B gates: `cargo test -p nullwake-sim --test gates_m6b`.
- M6B CLI: `nullwake uncertainty …` (see `docs/architecture/uncertainty-cli.md`).
- M6B locked (Directive 029).
- M6C: reviewed bindings default-deny; ensembles via authoritative engine (ADR-0019).
- M6C gates: `cargo test -p nullwake-sim --test gates_m6c`.
- M6C CLI: `nullwake ensemble …` (see `docs/architecture/ensemble-cli.md`).
- Grids are not probability samples; unknown dependence ≠ independence.
- M6C locked (Directive 031).
- M6D: competing hypotheses + prediction contracts + compatibility (ADR-0020).
- M6D gates: `cargo test -p nullwake-sim --test gates_m6d`.
- M6D CLI: `nullwake hypothesis …` (see `docs/architecture/hypothesis-cli.md`).
- Compatible ≠ true; missing ≠ negative; prospective ≠ retrospective; both-compatible ≠ equally probable.
- Local prediction locks ≠ authenticated preregistration; fixture independence ≠ authenticity.
- M6D locked (Directive 033).
- M6E infrastructure locked (ADR-0021; Directive 034). CASE-001 archival snapshots and human-review seals are retained privately outside the OSS repository (`DATA_PROVENANCE.md`).
- M6E synthetic gates: `cargo test -p nullwake-sim --test gates_m6e` and `cargo test -p nullwake --test ingest_review_cli_batch`.
- M6E CLI: `nullwake ingest …` (see `docs/architecture/ingest-cli.md`).
- Availability ≠ authenticity; transcription ≠ original; translation ≠ observation; automated tests ≠ human review; recorded review ≠ authenticated identity.
- Geometry validity ≠ passage coverage ≠ human source verification.
- Calendar-date precision ≠ authenticity ≠ event chronology.
- Do not begin M7 without an explicit directive.
- Do not auto-bind historical claims to simulation parameters.

## Schema versions

Config / engine API: `1.0.0` · Output: `1.4.0` · Observation: `1.3.0` · Decision log: `1.2.0` · Message: `1.0.0` · Resource: `1.0.0` · Causal report: `1.0.0` · Terrain: `1.0.0`/`1.1.0` · Env fields: `1.0.0` · Coordinate ref: `1.0.0` · Decision output (LLM): `1.0.0` · Evidence source/record/claim/catalog/provenance: `1.0.0` · Uncertainty model/interval/distribution/dependency/constraint/catalog: `1.0.0` · Ensemble binding/scenario/sampling/sensitivity/report: `1.0.0` · Hypothesis/prediction/compatibility/comparison: `1.0.0` · Ingest artifact/acquisition/locator/transcription/translation/review/candidate/catalog: `1.0.0`.
