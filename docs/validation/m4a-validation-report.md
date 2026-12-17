# M4A validation report

**Date:** 2026-11-19  
**Baseline:** `5dd7c1fad6d1ec8cd9c0408e44e27e4a61c41e88`  
**Hardening:** Directive 009 simultaneous-decision snapshot (ADR-0008 amend)

## Test results

| Suite | Result |
|---|---|
| `cargo test --workspace` | **112** tests passed (incl. 20 `gates_m4a` + snapshot unit) |
| `cargo test -p nullwake-sim --features live-inference --test gates_m3b_http` | **9** passed |
| `cargo build --workspace --release` | OK |

## Experiments

| Exp | Config | Outcome |
|---|---|---|
| 001 Independent nav | `m4a_exp001_independent_nav.toml` | A→(60,20), B→(20,70); both `goal_satisfied` |
| 002 Isolation | alone vs with-B | Agent A trajectory/decisions identical |
| 003 Simultaneous | `m4a_exp003_simultaneous.toml` | At t=0: `alpha` then `zebra` by `order_key` |
| 004 Latency | baseline vs skewed | Identical `final_state_hash` / trajectories |
| 005 Cross-agent tamper | authenticated replay | Rejected (digest / structure) |
| 006 Policy failure | `isolate_agent` | B isolated at start; A reaches goal; `abort_experiment` still aborts |

## Replay hashes (Exp001)

| Field | Value |
|---|---|
| `final_state_hash` | `cd9756c6d892be3fa757358bfedfef517c49f0e2360c1154cf9c1b53c5eb1beb` |
| `config_digest` | `374383c3dfbfb96607ab93cd934aed4ae93c6564728cf669740a4e6ef5367995` |
| agent-a state hash (prefix) | `55e58ac78db93ad8…` |
| agent-b state hash (prefix) | `7598a32cd7782e7b…` |
| Decision order | `(0,a,0@0) (1,b,0@0) (2,a,1@60) (3,b,1@70)` |
| Dual-run compare | `identical: true` |

## Performance (release, matched 120s / 10s step, warmup 2, iters 10)

| Config | mean_ms | min_ms | max_ms |
|---|---:|---:|---:|
| env only | 0.026 | 0.026 | 0.027 |
| 1 autonomous | 0.051 | 0.043 | 0.075 |
| 2 autonomous | 0.087 | 0.074 | 0.121 |
| 4 autonomous | 0.127 | 0.106 | 0.172 |
| 9 autonomous | 0.277 | 0.225 | 0.313 |

No performance thresholds asserted.

## Scheduling decisions (ADR-0008)

1. Physics → apply prior actions → completion schedules → **PreDecisionSnapshot** → observe all → decide/inject by `agent_id` → apply new proposals once.
2. Global `order_key`; per-agent contiguous `decision_index`.
3. Sequential inference; wall-clock latency does not advance `SimClock`.
4. `on_agent_policy_failure`: `abort_experiment` (default) | `isolate_agent`.
5. Decision schema remains `1.2.0` (no field change for the snapshot amend).

## Observation isolation

Self `agent_id`, own goals, own last outcome, shared ambient scalars only. Peer ids absent from observation JSON (Gate D/M).

## Known limitations / M4B prerequisites

- No peer sensing, communication, cooperation, or collision.
- No parallel inference.
- Nine-agent support is a scalability check only.
- M4B needs an explicit sensing/interaction contract before any shared observation fields.

## Working tree

Committed after Directive 009 validation (see git log).
