# ADR-0003: Fixed time steps (M1)

**Status:** Accepted  
**Date:** 2026-11-19

## Context

The planning document mentions adaptive time steps and an event queue. The kickoff requires fixed steps and explicit duration/step semantics, including uneven durations.

## Decision

1. M1 uses a **fixed** `time_step_seconds`.
2. The engine advances while `now + step <= end`.
3. Any leftover time is reported as `remainder_seconds` and is **not** partially stepped.
4. Adaptive stepping and a general event queue are deferred until agents or discontinuous events require them.

## Consequences

- Uneven durations are well-defined and tested.
- No hidden wall-clock coupling.
- Later event scheduling must preserve deterministic ordering rules in a new ADR.
