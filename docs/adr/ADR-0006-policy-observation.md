# ADR-0006: Policy and observation architecture (M3A)

**Status:** Accepted  
**Date:** 2026-11-19

## Context

M3 requires autonomous decisions without contaminating physics. M2 already separates action requests from resolution.

## Decision

1. **`AgentPolicy` trait** receives `&AgentObservation` + `&DecisionContext` and returns `PolicyDecision`. It never holds `&mut` world state.
2. **Observations** are bounded value types (schema `1.1.0`) with explicit knowledge sources (`direct_observation`, `configured`, `inferred`, `remembered`). Permitted fields only — see module docs on `observation`.
3. **Decision schedule** is independent of the physics tick; times may fall between ticks and reuse M2 breakpoints.
4. **Instant order at T:** physics → apply queued actions → completion-triggered schedule update → ≤1 policy decision → apply newly injected actions.
5. **Zero-time guard:** `MAX_DECISIONS_PER_INSTANT = 1`.
6. **`GoalSeekingPolicy`** is a deterministic baseline, not a scientific model of human behavior.
7. **Replay** uses `ReplayPolicy` / `run_with_decision_replay` to reproduce physics from recorded decisions without re-invoking the live policy. Structural validation ≠ authentication; use `run_with_decision_replay_authenticated` + `DecisionLogManifest` for trusted evidence.
8. **Config:** optional `[agents.policy]` with `kind = "goal_seek"`; absent → M2 scripted behavior. Optional `schedule_decision_on_completion` (default true) and `extra_decision_unix_seconds` support deferred recognition.

## Recognition timeline (do not conflate)

| Instant | Field / event | Meaning |
|---|---|---|
| Physical completion | `ActionEvent` Completed / `physical_event_unix_seconds` | Resolver finished the action |
| Policy observation | `policy_observation_unix_seconds` | Decision that first saw that outcome |
| Goal declared | `DecisionRecord.sim_unix_seconds` with `GoalSatisfied` | Policy declared the goal satisfied |

These may coincide (completion-triggered decide) or diverge (deferred recognition).

## Determinism vs validity

| Kind | Meaning |
|---|---|
| Simulation determinism | Same config/seed/engine → same physics trajectory |
| Policy determinism | Same observations → same decisions for a policy version |
| Scientific behavioral validity | Whether the policy models real humans — **not claimed by M3A** |

## Consequences

- Future utility/LLM policies plug into the same trait without engine changes.
- Comparing invented policies does not establish historical truth.
- A self-consistent but modified decision log must not be treated as authenticated original evidence.
