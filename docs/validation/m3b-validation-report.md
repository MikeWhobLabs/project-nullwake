# M3B validation report

**Status:** Validated and committed (Directive 007)  
**Baseline:** `89bd2f82f2fef71b7e89617cfd4d8c0a8a988a65`  
**Assessment:** `docs/m3b-baseline-assessment.md`

## Suites

| Suite | Result |
|---|---|
| `cargo test --workspace` | **89 passed** (default features; HTTP suite separate) |
| `cargo test -p nullwake-sim --features live-inference --test gates_m3b_http` | **9 passed** |
| `cargo build --release` | OK |
| Live Ollama exp006 | **OK** (local only) |

## Live inference (Ollama)

| Field | Value |
|---|---|
| Endpoint | `http://127.0.0.1:11434/v1/chat/completions` |
| Model | `llama3.2:latest` |
| Final position | (60, 20) |
| `final_state_hash` | `9d3455641a6b69e402910ce4c5c15c8282fff5a342e469aea137197e4741fff4` |
| Decisions | 2 (walk@0, walk@60; second was re-issue at goal) |
| Wall-clock latency | 454 ms + 331 ms (recorded; sim duration still 120 s) |
| Tokens | 644 + 711 total_tokens |
| Observation keys | bounded set only (no terrain/RNG/other agents) |
| Replay without provider | identical hash |
| Tampered manifest | rejected |

## Experiment outcomes

| Exp | Result |
|---|---|
| 001 mock nav | (60,20); hash `9d345564…fff4` |
| 002 malformed | `PolicyFailure` / explicit fallback |
| 003 timeout | `PolicyFailure` |
| 004 replay | identical hash |
| 005 identical control | goal_seek vs mock share hash |
| 005 divergence | navigate_away → (10,80); different hash/actions/trajectory |
| 006 live | succeeded (see above) |

## HTTP fault injection

Stub server validated: valid+tokens, malformed content, missing fields, timeout bound, disconnect, HTTP 503, cancel-before-send, invalid action rejected by proposal validator, in-flight cancel does **not** abort blocking ureq.

## Cancellation

| Capability | Supported |
|---|---|
| Cancel before send | yes |
| Cancel after response | yes |
| Abort in-flight ureq | **no** |
| Bound wait | `timeout_ms` |

## Untested live-provider capabilities

- Non-Ollama OpenAI-compatible servers (LM Studio was not listening)
- Streaming responses
- Tool/function calling
- Provider-specific JSON-mode fields
- Authenticated remote APIs (intentionally out of scope)

## Known limitations

- Fresh LLM inference is not assumed deterministic across runtimes
- Digests are content fingerprints, not signatures
- Single agent only

## Scientific caveat

Live navigation success does **not** establish scientific behavioral validity.
