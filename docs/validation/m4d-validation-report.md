# M4D validation report

**Date:** 2026-11-19  
**Baseline:** `8f872a8d6d805783c4d4df2f5b2d2662886730b0` (M4C)  
**Directive:** 014 — Integrated Causal Experiments  
**Commit status:** locked under baseline review

## Implemented modules

| Module | Role |
|---|---|
| `policy::CacheExpeditionPolicy` | FSM over send / walk / acquire |
| `config::AgentPolicyConfig::CacheExpedition` | Versioned policy params (known coords optional) |
| `causal::CausalCompareReport` | Factorial metrics + descriptive contrasts |
| `configs/examples/m4d_factor_{a,b,c,d}.toml` | Primary 2×2 cells |
| `configs/examples/m4d_exp005_latency.toml` | Latency sensitivity |
| `tests/gates_m4d.rs` | Gates A–R + experiments 001–010 |
| ADR-0011 | Composition + causal methodology |

## Policy composition

Phases: `seeking_information` → `navigating` → `acquiring` → `completed` | `blocked`.

Priority: terminal outcomes → share once → acquire → walk → seek/wait. Destinations only from configured known coords, delivered `location_report`, or locally observed resources. Rationale tags `phase=…`. Not a human behavioral model.

## Schema / provenance

| Artifact | Version | Notes |
|---|---|---|
| Observation | 1.3.0 | Unchanged from M4C |
| Output | 1.4.0 | Unchanged from M4C |
| Decision log | 1.2.0 | Phase recorded in `rationale` |
| Causal report | 1.0.0 | New machine-readable factorial artifact |

## Tests

| Suite | Result |
|---|---|
| `cargo test --workspace` | **187** passed (incl. 21 `gates_m4d`) |
| HTTP `gates_m3b_http` | **9** passed |
| Release build | OK |
| Gates A–R | Pass |
| Exp 001–010 | Pass |
| CLI replay compare (factor D) | `identical: true` |

## Factorial results

| Cell | Comms | Supply | A alloc | B alloc | Msgs delivered | `final_state_hash` |
|---|---|---|---|---|---|---|
| A | off | 1 | 1 | 0 | 0 | `53e49dc7…a0a7` |
| B | on | 1 | 1 | 0 | 1 | `fbbd2553…a4b` |
| C | off | 2 | 1 | 0 | 0 | `9323b2a5…488e` |
| D | on | 2 | 1 | 1 | 1 | `46bc0b6a…0ba7` |

Cell D: both allocate.

### Condition B causal trace (comms on, supply 1)

| T | Agent B | Notes |
|---|---|---|
| 0 | `seeking_information` / Deferred | No inbox yet |
| 1 | `navigating` / `walk_to(60,20)` | Inbox delivers `location_report` |
| 1–70 | Walk in progress | Distance ≈ 63.25 m at 1 m/s |
| 60 | — | **Agent A allocates** the only unit (`available` 1→0) |
| 70 | Arrives at cache `(60,20)` | Walk Completed |
| 70 | `blocked` / `GoalUnreachable` | Observes resource with `available=0` |

**Verdict:** B **reached** the cache. B did **not** issue `AcquireResource`. B did **not** receive an allocation rejection. Failure mode is pre-attempt observation of depleted supply (`phase=blocked: observed supply insufficient`), not contention arbitration at the same timestamp.

Conservation: initial 1 = available 0 + allocated 1 (A only).

## Causal contrasts (selected)

Interaction = `(Y_D − Y_C) − (Y_B − Y_A)`.

| Metric | Interaction | Δcomms@s1 | Δcomms@s2 | Δsupply@off | Δsupply@on |
|---|---|---|---|---|---|
| `agent_b_allocated` | **+1** | 0 | 1 | 0 | 1 |
| `total_allocated` | 1 | 0 | 1 | 0 | 1 |
| `agent_a_allocated` | 0 | 0 | 0 | 0 | 0 |
| `messages_delivered` | 0 | 1 | 1 | 0 | 0 |
| `total_travel_distance_m` | 0 | 63.25 | 63.25 | 0 | 0 |

### Claim hygiene (synthetic ≠ real-world)

These contrasts measure **deterministic synthetic mechanism composition** under a scripted FSM. They do **not** support inferences about human decision quality, survival, welfare, leadership, trust, or historical Dyatlov behavior. No p-values or confidence intervals. Supported: with sensing off, enabling communication is what lets B navigate and (when supply≥2) acquire. Unsupported: realism claims, statistical generalization, welfare interpretations.

## Experiments 005–010 (summary)

| Exp | Outcome |
|---|---|
| 005 Latency | Delivery time ≥ latency-0 baseline; both still allocate under supply=2 |
| 006 Contention | Simultaneous informed acquire → 1 Allocated (agent-a) + 1 Rejected |
| 007 Replay/tamper | Hash match on replay; authenticated reject on action/payload rewrite |
| 008 Isolation | B observations empty of resources/inbox when comms off |
| 009 Decision trigger | Delivery schedules recipient decision at delivery time |
| 010 Factorial report | Machine-readable JSON + interpretation string |

## Performance (release, warmup 1, iterations 5)

| Config | mean_ms | min_ms | max_ms |
|---|---|---|---|
| Environment only (`synthetic_flat_env`, 3600s) | 0.025 | 0.025 | 0.027 |
| Factor A (comms off, supply 1) | 0.111 | 0.093 | 0.132 |
| Factor D (comms on, supply 2) | 0.134 | 0.115 | 0.157 |

No performance thresholds asserted.

## Integration defects fixed during M4D

- Trajectory length used nonexistent `.x_m` — switched to `.position`.
- Causal metrics moved `agents` before summing group totals — compute totals first.
- Spurious `2.0 as u64` comparison cleaned up.

## Known limitations / next

- No physics, physiology, collisions, trust, or historical reconstruction.
- ID arbitration remains artificial (ADR-0010).
- Phase provenance is rationale-tagged, not a separate schema field.
- Do not start M4E / physics expansion until this milestone is reviewed and committed.

## Working tree

Locked from baseline `8f872a8` after final validation.
