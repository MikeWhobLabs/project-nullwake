# M3B baseline assessment

**Baseline commit:** `89bd2f82f2fef71b7e89617cfd4d8c0a8a988a65`  
**Working tree:** clean  
**Verification:** 72 tests passed; `cargo build --release` OK  
**Date:** 2026-11-19

## Reviewed

- ADR-0005 (scripted actions / sub-tick) and ADR-0006 (policy / observation / replay)
- `policy`, `observation`, `decision`, `controller`, `engine` replay paths

## Architectural conflicts (resolved, not weakened)

| Conflict | Resolution |
|---|---|
| Sync `AgentPolicy::decide` vs async LLM I/O | Adapter is invoked **inside** `decide` while simulation is paused; wall-clock latency must not advance sim time |
| HTTP in deterministic core | Inference adapters live behind an explicit boundary; live HTTP is feature-gated (`live-inference`); CI uses mock only |
| Non-deterministic model output vs replay | Record validated proposals; replay uses `ReplayPolicy` without invoking the provider |
| Stale responses | `request_id` binds response to one decision request; mismatch → rejection |
| Soft failure vs silent skip | `on_failure`: `abort` (structured policy failure) or explicit `fallback` (recorded) |

## Guarantees preserved

- Physics ownership by `ActionResolver`
- Bounded observations only
- `MAX_DECISIONS_PER_INSTANT = 1`
- Decision-manifest authentication
- M0–M3A tests remain the CI floor
