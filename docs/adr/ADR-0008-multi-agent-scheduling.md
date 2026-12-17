# ADR-0008: Multi-agent isolation and deterministic scheduling (M4A)

**Status:** Accepted  
**Date:** 2026-11-19  
**Amended:** 2026-11-19 — simultaneous-decision pre-decision snapshot

## Context

M3A/M3B support a single autonomous agent. M4A requires multiple independent agents sharing one deterministic physical environment without accidental communication, observation leakage, or nondeterministic scheduling from wall-clock inference latency.

Before M4B introduces peer sensing or shared-world interactions, simultaneous decisions at the same simulation timestamp T must observe a single immutable pre-decision world — not a world partially mutated by earlier same-T proposals.

## Decision

### Shared world, private minds

- Agents share terrain, prescribed environment scalars, and the `ActionResolver`.
- Each agent has independent identity, pose, movement state, policy config, decision schedule, private policy state, and action/decision history.
- Policies receive only an owned `AgentObservation` for that agent. Other agents' goals, decisions, histories, and private state are never included.
- M4A does **not** expose peer agents in the observation schema (no sensing, collision, or social channels).

### Global event total order at timestamp T

1. Integrate physics for the segment ending at T.
2. Apply **previously scheduled** physical actions at T, ordered by `(script_index, action_id)`.
3. Apply completion-triggered schedule updates (controllers visited in ascending `agent_id`).
4. Capture an immutable **`PreDecisionSnapshot`** (agent kinematics, latest terminal outcomes, ambient scalars).
5. Generate bounded observations for **all** agents scheduled to decide at T from that snapshot.
6. Collect / commit action proposals in ascending `agent_id` order (sequential inference; inject only; wall-clock may pause; `SimClock` does not advance).
7. Validate and apply all newly injected proposals once, under `(script_index, action_id)` ordering.

**No agent's observation at T may include effects of another agent's newly proposed action at that same T.**

`PreDecisionSnapshot` is an engine-internal type. It is never passed through policy APIs and must not be used to smuggle hidden authoritative handles.

Global `order_key` increments once per recorded decision across all agents. Per-agent `decision_index` remains contiguous from 0 for that agent only.

Do **not** rely on `HashMap` iteration, thread scheduling, or inference completion order.

### Schema / hash note

Decision record schema version remains `1.2.0`. The simultaneous-decision amend changes **when** same-T proposals are applied (after all observations), not the serialized observation fields. With M4A self-only observations and no cross-agent physics, single-agent and current multi-agent experiment hashes remain compatible with the prior M4A implementation. Future peer-coupled physics may change world hashes under this contract by design.

### Inference scheduling

- External inference is **sequential** in the agent_id order above.
- Wall-clock latency (including mock `latency_ms`) may pause the host process; `SimClock` does not advance during inference.
- Every inference request records `agent_id` and `request_id` in decision provenance.
- Parallel inference is deferred until ordering and replay guarantees are proven (not M4A).

### Policy failure semantics

Config `on_agent_policy_failure`:

| Value | Behavior |
|---|---|
| `abort_experiment` (default) | Any `PolicyFailure` aborts the entire run |
| `isolate_agent` | Failed agent is marked failed, logs `PolicyFailed`, clears its schedule; other agents continue |

Per-provider `on_failure` (`abort` / `fallback_no_action`) still applies inside an agent's LLM policy before the experiment-level mode.

### Capacity

`MAX_AGENTS = 9` is a scalability ceiling for benchmarks, not permission for social interaction.

### Replay

- Decision logs merge by ascending `order_key`.
- Manifests include sorted `agent_ids`.
- Authenticated replay rejects digest mismatch, count mismatch, agent_id set mismatch, cross-agent observation substitution, duplicate identities, reordered simultaneous decisions, and modified payloads.
- Replayed observations must match the pre-decision snapshot contract (same digests / order).

### Interaction boundary (M4B implemented on this contract)

M4B peer sensing and messaging read **only** from `PreDecisionSnapshot` / delivered inboxes when constructing same-T observations. See ADR-0009.

Still deferred (M4C+): physical collision, shared resources, trust/persuasion, broadcast.

## Consequences

- Two (or more) agents can navigate independently with identical physics semantics to M3A.
- Adding an unrelated agent must not alter another agent's trajectory when physics have no cross-agent coupling (true for M4A without collisions).
- Single-agent configs remain valid (one entry in `agents`): one observation, one decide, one apply batch.
- Explicit communication is available under ADR-0009 without violating this snapshot barrier.
