# ADR-0010: Deterministic shared-resource resolution (M4C)

**Status:** Accepted  
**Date:** 2026-11-19  
**Depends on:** ADR-0008 (pre-decision snapshot), ADR-0009 (information exchange)

## Context

M4B locked information exchange without physical interaction. M4C must allow multiple agents to compete for finite shared resources while preserving conservation, observation isolation, deterministic scheduling, and replay integrity.

## Decision

### Resource model

- Stationary `supply_cache` with discrete indivisible units.
- Fields: stable id, position, type, initial/available quantity, unit, interaction radius, observation radius, schema version.
- No crafting, regeneration, consumption, or destruction in M4C.
- Conservation invariant: `initial_quantity = available_quantity + Σ agent_allocations`.

### Observation

- Resource views in `AgentObservation.resources` derive only from the immutable pre-decision resource snapshot.
- Visibility: agent distance ≤ `observation_radius_m`.
- Acquisition eligibility distance: ≤ `interaction_radius_m`.
- Never expose pending requests, peer intentions, or private policy state.
- Same-T acquisitions must not alter another agent's observation at T.

### Acquisition

- Policy action: `AcquireResource { resource_id, quantity }` (positive integer).
- Policies request; `ResourceWorld` validates and allocates. Policies never mutate quantities.
- All-or-nothing per request (no partial fills in M4C).

### Same-T protocol

1. Physics / prior events  
2. Pre-decision snapshot (agents + resources)  
3. Observations + decisions (ascending `agent_id`)  
4. Queue acquires into a batch  
5. Apply physical injections; flush messages  
6. **Resolve resource batch** with explicit arbitration  
7. Record events; state visible to subsequent observations  

### Arbitration (artificial)

Competing same-T requests are sorted by ascending `(agent_id, resource_id)`.

This is an **explicit artificial tie-break**, not a model of physical priority, fairness, strength, or first-mover advantage. Insertion order of requests must not affect outcomes. Swapping agent identities may change the winner — documented model limitation. Ties are never randomized.

Wall-clock inference latency must not affect allocation.

### Ledger and events

- Minimal per-agent allocation ledger (not a general inventory).
- Versioned `ResourceEvent` records request, allocation, rejection reason, arbitration order, before/after quantities.
- Replay recomputes allocations from recorded requests through the resolver; recorded outcomes are compared, not trusted as authoritative inputs.
- Authenticated manifests cover acquire actions in the decision log; tampering fails verification.

### Schema bumps

| Artifact | Version | Change |
|---|---|---|
| Observation | `1.3.0` | `resources`, `last_resource_outcome`, `acquire_resource` |
| Output | `1.4.0` | `resource_events`, `resource_state` |
| Resource / event | `1.0.0` | New |
| Physical hash | — | Includes resource ledger |

## Consequences

- Contention is experimentally demonstrable (Exp002) with exactly one winner for a single unit.
- Conservation is checked after every batch and at run end.
- M4A/M4B snapshot barriers are preserved.
- Full inventory, collisions, physiology, trust, and historical reconstruction remain out of scope (M4D+).
