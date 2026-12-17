# Architecture overview

Project Nullwake is a headless forensic simulation laboratory.

## Boundaries

| Concern | Status | Location |
|---|---|---|
| Experiment configuration | M0+ | `nullwake-sim::config` |
| Simulation clock | M1 | `nullwake-sim::time` |
| Seeded RNG contract | M1 (unused by physics) | `nullwake-sim::rng` |
| Terrain (synthetic) | M1 | `nullwake-sim::terrain` / `space` |
| Environmental state | M1 | `nullwake-sim::environment` |
| Agent state | M2+ | `nullwake-sim::agent` (multi-agent M4A) |
| Agent observations | M2–M4A | `nullwake-sim::observation` (self-only) |
| Scripted action input | M2 | `nullwake-sim::action` / config script |
| Autonomous policy | M3A–M4A | `nullwake-sim::policy` / `llm_policy` / `controller` |
| Inference adapters | M3B+ | `nullwake-sim::inference` (sequential; live HTTP feature-gated) |
| Decision log / schedule | M3A–M4A | `nullwake-sim::decision` (`order_key` + per-agent index) |
| Action validation + resolution | M2+ | `nullwake-sim::resolver` / `proposal` |
| Engine loop | M1–M4A | `nullwake-sim::engine` |
| Output / compare | M1+ | `nullwake-sim::output`, `compare`, `policy_compare` |
| Provenance / uncertainty | M0 | `nullwake-sim::provenance` |
| Human physiology models | Reserved (unmodeled) | agent reserved fields |
| Visualization | Forbidden in core | — |

## Foundational rule

**The simulation engine owns physical reality. Intelligence proposes; physics disposes.**

## Runtime flow (M4A)

```
config.toml
   → validate (≤9 unique agents; failure mode)
   → SimClock + EnvironmentState + AgentState(s) + controllers (sorted by agent_id)
   → process instant t0 (actions + decisions in agent_id order)
   → each tick interval (from, to]:
        advance env to `to`
        sub-tick breakpoints: actions, waits, decisions
        at T: physics → apply prior actions → schedules → PreDecisionSnapshot
             → observe all → decide/inject (agent_id order) → apply new proposals
        tick-aligned trajectory snapshot
   → merge decision logs by order_key
   → result.json (env + agents + events + decisions + hashes)
```

## Action / decision ordering

Physical: ascending `(at_unix_seconds, script_index, action_id)`.  
Decisions at equal T: shared pre-decision snapshot; commit by ascending `agent_id`; apply after all observations (ADR-0008).  
Details: `docs/architecture/action-scheduling.md`.

## Determinism rules

- Simulation time ≠ wall-clock time
- Config immutable per run (seed override writes effective config)
- No global RNG; M2 physics does not consume the seed stream
- Semantic compare includes agents, trajectories, and action events
- Wall-clock metadata excluded from compare

## Crate layout

```
crates/nullwake-sim   # library
crates/nullwake       # CLI
```
