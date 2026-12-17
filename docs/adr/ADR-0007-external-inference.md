# ADR-0007: External inference integration (M3B)

**Status:** Accepted  
**Date:** 2026-11-19

## Context

M3A established `AgentPolicy` with deterministic goal-seeking and recorded-decision replay. M3B must allow an external language model (or other learned policy) to propose actions without contaminating physics or pretending model output is deterministic.

## Decision

1. **Boundary:** Simulation pauses at a scheduled decision timestamp, builds an immutable `AgentObservation`, and calls an `InferenceAdapter`. Wall-clock inference latency never advances `SimClock`.
2. **Adapter trait:** Provider-neutral `InferenceAdapter` with mock (CI) and optional OpenAI-compatible HTTP (`live-inference` feature).
3. **Request binding:** Each call has a `request_id` derived from agent, decision index, sim time, and observation digest. Stale responses are rejected.
4. **Validation:** Structured JSON proposals are validated independently (`proposal` module) before any resolver injection. Malformed/unauthorized proposals never mutate state.
5. **Failure modes:** `on_failure = abort` (structured `PolicyFailure`) or `fallback_no_action` (explicit, recorded). No silent substitution.
6. **Provenance:** Decision records carry optional `InferenceProvenance` (provider, model, prompt versions, digests, latency, tokens, validation status).
7. **Replay:** Recorded validated actions replay via existing `ReplayPolicy` without invoking the provider. Manifest authentication remains required for trusted evidence claims.
8. **Retries:** Bounded (`MAX_INFERENCE_RETRIES = 2`); only transient classes retry.

## Reproducibility kinds (do not conflate)

| Kind | Claim |
|---|---|
| Physical simulation reproducibility | Same config + seed + engine → same physics |
| Recorded-decision replay | Same decision log → same physics without LLM |
| Fresh model inference | **Not assumed**; may vary across runtimes |

## Security / trust boundaries

- Policies never receive `&mut` world state or hidden authoritative references.
- API keys only via env var name in config (`api_key_env`), never inline secrets.
- Live HTTP is feature-gated and excluded from ordinary CI.

## Consequences

- Deterministic and LLM policies are interchangeable under matched environments.
- Successful replay does **not** prove deterministic model inference.
- Multi-agent, physiology, and historical personalities remain out of scope (M4+).
