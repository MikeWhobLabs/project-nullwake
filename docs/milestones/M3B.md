# M3B — Pluggable intelligence / LLM policy integration

## Status

**Complete — live-validated and committed (Directive 007).**

## Capabilities

- `InferenceAdapter` boundary (mock + optional OpenAI-compatible HTTP)
- Versioned system contract + neutral synthetic profile prompts
- Independent proposal validation (`request_id`, bounds, availability)
- `LlmAgentPolicy` with abort / explicit fallback failure modes
- Inference provenance on decision records
- Policy comparison harness (`PolicyCompareReport`)
- Recorded-decision replay without provider

## Experiments

| ID | Config | Expected |
|---|---|---|
| 001 | `m3b_exp001_mock_nav.toml` | Reach (60,20); reproducible |
| 002 | `m3b_exp002_malformed.toml` | `PolicyFailure` (abort) |
| 003 | `m3b_exp003_timeout.toml` | `PolicyFailure` (timeout) |
| 004 | replay of 001 | Identical `final_state_hash` |
| 005 | goal_seek vs mock LLM | Structured comparison |
| 006 | `m3b_exp006_live_optional.toml` | Optional; needs `live-inference` + local server |

## Not in M3B

Multi-agent, physiology, historical personalities, Dyatlov hypotheses, M4 interaction.
