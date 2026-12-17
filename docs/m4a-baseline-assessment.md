# M4A baseline assessment

**Baseline commit:** `5dd7c1fad6d1ec8cd9c0408e44e27e4a61c41e88`  
**Working tree at assessment:** clean (pre-implementation)  
**Post-M4A verification:** 106 workspace tests + 9 HTTP (`live-inference`) + release OK  
**Date:** 2026-11-19

## Architectural conflicts (resolved without weakening M0–M3B)

| Conflict | Resolution |
|---|---|
| Config hard-caps `agents.len() <= 1` | Raise to 9 for M4A scalability check; single-agent configs unchanged |
| Engine owns one `Option<AgentController>` | Own `Vec<AgentController>` sorted by `agent_id` |
| Global `decision_index` contiguous across log | Per-agent contiguous indices; global `order_key` total order |
| Same-T decisions + completions | ADR-0008: physics → actions → completion schedules → decisions by `agent_id` → inject/apply per agent |
| LLM wall-clock latency vs determinism | Sequential inference in `agent_id` order; outcomes independent of latency |
| One agent `PolicyFailure` aborting all | Explicit `on_agent_policy_failure`: `abort_experiment` (default) or `isolate_agent` |
| Observation leakage | Unchanged schema; still self-only; no other-agent fields |

## Guarantees preserved

- Physics ownership by `ActionResolver`
- Bounded self-observations only
- `MAX_DECISIONS_PER_INSTANT = 1` **per agent**
- Decision-manifest authentication
- Single-agent configs remain valid
