# M3A baseline assessment

**Date:** 2026-11-19  
**Baseline commits:** `f40497e` (M0–M1), `3a55d68` (M2), `d7b3bed` (docs)

## Verification

- Working tree: clean
- `cargo test --workspace`: 41 passed
- `cargo build --workspace --release`: OK
- Sub-tick action scheduling (ADR-0005) reviewed

## Architectural fit

| Concern | Finding |
|---|---|
| Policy vs physics | M2 already separates requests (`ScriptedAction`) from resolution — extend with policy→action injection |
| Sub-tick decisions | Reuse `(from, to]` breakpoints; add decision timestamps alongside actions/waits |
| M1/M2 compatibility | Optional `agents.policy`; absent → scripted/env-only paths unchanged |
| Observation isolation | Expand `AgentObservation` as a value type; policies never receive `&mut` world state |

## Conflicts

**None blocking.** Mid-tick decisions require engine orchestration of breakpoints (physics → scripted → decision → injected actions) documented in ADR-0006.

## Scientific caveat (not implemented)

Comparing invented policies does not validate historical human behavior. M3A provides comparison machinery only.
