# M4B validation report

**Date:** 2026-11-19  
**Baseline prior:** `5bb7d8e02c1f4f11b5cfafcd8badf387906163df`  
**Directive:** 011 — Communication Semantics and Baseline Lock

## Schema bumps (explicit)

| Artifact | From → To | Why |
|---|---|---|
| Observation | 1.1.0 → **1.2.0** | `peers`, `inbox`, `send_message` |
| Output / bundle | 1.2.0 → **1.3.0** | `message_events`, `message_counts` (+ `undelivered_at_end`) |
| Message | — → **1.0.0** | New channel |

Decision log remains `1.2.0`. Empty peers/inbox still bump observation digests via schema_version.

## Timing contract (locked)

| Rule | Guarantee |
|---|---|
| Latency 0 | Minimum **one simulation-second** delay (`send+1`), not instantaneous |
| Latency ≥ 1 | Exact `send + latency` |
| Sub-tick physics | Compatible; no same-T message microsteps in M4B |
| End of window | Pending → `UndeliveredAtEnd` (not silent) |
| Overflow | Checked add; reject on overflow |
| Zero-time loops | Impossible under ≥1s delivery barrier |

Tradeoff documented in ADR-0009 for future same-T microstep reconsideration.

## Identity digests

`CompareReport` exposes: `physical_state_identical`, `final_state_hash`, `config_digest`, `decision_log_digest`, `message_events_digest`. Factorial A/B (and C/D) share physical hash while config digests differ.

## Tests

| Suite | Result |
|---|---|
| `cargo test --workspace` | **147** passed (incl. 21 `gates_m4b` + message unit hardening) |
| HTTP `gates_m3b_http` | **9** passed |
| Release build | OK |
| Gates A–T + Exp006 | Pass |
| Deterministic replay (Exp004) | Pass |
| Authenticated tamper (Exp007) | Pass |

## Experiments

| Exp | Outcome |
|---|---|
| 001 Perception radius | `peer-near` visible at 10 m; `peer-far` at 20 m not |
| 002 Delivery | Created @0, delivered @10 (latency 10 exact) |
| 003 Zero-latency barrier | Delivered @1; B inbox empty at t=0 |
| 004 Info transfer | B reaches (60,20); 1 sent / 1 delivered |
| 005 Comms disabled | B stays (10,10); 0 messages |
| 006 Factorial | A≈B physical; C/D transfer; compare digests diverge |
| 007 Tamper | Authenticated replay rejects payload rewrite |

## Edge cases (explicit outcomes)

Invalid recipient, self-message, duplicate id, queue/inbox capacity, retention expiry, simultaneous delivery order, sender/recipient isolation vs pending delivery, undelivered-at-end, overflow — all emit events/errors; none silently drop without a recorded outcome.

## Provenance

Inbox + decision-log observations preserve sender, recipient, payload, send/delivery times, message id. Receipt ≠ belief/trust/accuracy.

## Known limitations / M4C risks

- No collisions, shared resources, trust, or social models
- No broadcast / NL free-text baseline
- Sensing is synthetic Euclidean only
- Zero latency always bumps to send+1 (revisit microsteps later)
- Physical interaction between agents not yet modeled (M4C)
- Isolation still delivers into inbox (recipient may not decide) — intentional for M4B channel semantics
