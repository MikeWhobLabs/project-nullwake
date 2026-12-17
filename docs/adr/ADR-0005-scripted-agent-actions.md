# ADR-0005: Scripted agent actions and movement (M2)

**Status:** Accepted (amended 2026-11-19 — sub-tick resolution)  
**Date:** 2026-11-19

## Context

M2 introduces one scripted human. The engine must own physical reality; agents only request actions.

Initial M2 applied actions only when `at_unix_seconds` equalled a tick boundary. That silently dropped mid-tick actions (e.g. stop at t=15 with a 10 s step).

## Decision

1. **Boundary:** `ScriptedAction` is a request. `ActionResolver` validates and mutates authoritative `AgentState`.
2. **Actions:** `wait`, `walk_to`, `stop` only.
3. **Time:** Actions schedule on absolute integer simulation unix seconds, never wall-clock.
4. **Sub-tick resolution:** Within each tick interval `(from, to]`, physics advances in segments split at:
   - scheduled action times in `(from, to]`
   - natural wait-completion times in `(from, to]`
5. **Instant semantics at time T:** arrive via physics ending at T, then apply actions scheduled at T (ordered). Later same-instant actions may interrupt earlier ones.
6. **Ordering:** ascending `(at_unix_seconds, script_index, action_id)`.
7. **Movement:** Straight-line at constant configured `walk_speed_m_s`. Segment distance cap = `quantize(speed * dt_seconds)`. Positions quantized to micrometres (1e-6 m).
8. **Domain:** Axis-aligned rectangle `[0, width_m] × [0, height_m]`. Out-of-bounds destinations rejected (no teleport). Flat terrain is convex.
9. **Trajectory samples** remain tick-aligned; mid-tick events carry positions in `action_events`.
10. **Reserved physiology** is serialized with `modeled: false` and must not affect outcomes.
11. **Cardinality:** At most one agent until M4.

## Consequences

- Stop at t=15 with 10 s ticks and 1 m/s yields a 15 m displacement.
- Tick size still controls environment checkpoint cadence and trajectory sample rate; it does not quantize action times.
- Determinism preserved: breakpoints are integer seconds from the script/wait intents only.
