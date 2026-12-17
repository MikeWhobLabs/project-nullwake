# M4C validation report

**Date:** 2026-11-19  
**Baseline:** `ef31075e6a1c4d1419200ed0b73081e5f52893eb`  
**Directive:** 012 — Shared Resources and Physical Contention  
**Commit status:** locked under Directive 013

## Schema bumps

| Artifact | From → To | Why |
|---|---|---|
| Observation | 1.2.0 → **1.3.0** | `resources`, `last_resource_outcome`, `acquire_resource` |
| Output | 1.3.0 → **1.4.0** | `resource_events`, `resource_state` |
| Resource / event | — → **1.0.0** | New |
| Physical hash | — | Includes resource ledger |

## Arbitration

Ascending `(agent_id, resource_id)` — **artificial** tie-break (ADR-0010). Insertion order ignored. Identity swap may change winner. Inference latency does not.

## Conservation

`initial = available + Σ allocations`. Asserted after every allocation batch and at run end. No negatives.

## Tests

| Suite | Result |
|---|---|
| `cargo test --workspace` | **166** passed (incl. 16 `gates_m4c`) |
| HTTP `gates_m3b_http` | **9** passed |
| Release build | OK |
| Gates A–P | Pass |

## Experiments

| Exp | Outcome |
|---|---|
| 001 Single acquire | available 3→2; agent-a alloc 1 |
| 002 Contention | exactly one Allocated (agent-a); one Rejected |
| 003 Sufficient | both succeed; available 0 |
| 004 Out of range | Rejected/OutOfRange; no mutation |
| 005 Arbitration | insertion order stable; ID swap documented |
| 006 Latency | identical allocations under swapped mock latency |
| 007 Replay/tamper | replay matches; authenticated reject on qty rewrite |
| 008 Conservation | 1+1+2 allocated; available 1; invariant holds |

## Replay hashes

| Experiment | `final_state_hash` |
|---|---|
| Exp001 | `785564fe18b0550fb70329552c5a2f11ee29d1202388874e36d9b6a86f576196` |
| Exp002 | `bc67c9764f8588131f99d76507e0a91ea3278f85bd960185fad98694609d9c12` |

## Performance (release, warmup 1, iterations 5)

| Config | mean_ms | min_ms | max_ms |
|---|---|---|---|
| Environment only (`synthetic_flat_env`, 3600s) | 0.031 | 0.024 | 0.058 |
| 1 agent / 1 resource | 0.053 | 0.050 | 0.059 |
| 2 agents / 1 resource | 0.065 | 0.054 | 0.093 |
| 4 agents / 1 resource | 0.101 | 0.087 | 0.130 |
| 9 agents / 1 resource | 0.204 | 0.179 | 0.245 |

No performance thresholds asserted.

## Known limitations / M4D prerequisites

- No inventory UI, crafting, regeneration, consumption
- No collisions / shared-space physics beyond discrete acquisition
- No trust, leadership, physiology, historical reconstruction
- ID-based arbitration is artificial (not physical priority)
- Same-T resource microsteps not introduced

## Working tree

Locked under Directive 013. M4D may proceed from this tip.
