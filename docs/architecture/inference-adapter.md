# Inference adapter contract (M3B)

```text
DecisionRequest  →  InferenceAdapter::infer  →  raw/structured response
                 →  parse + validate_proposal  →  PolicyDecision
                 →  controller injects action (physics owns resolution)
```

## Pause semantics

1. Sim reaches scheduled decision time T (sim clock frozen).
2. Build immutable observation + `DecisionRequest` (`request_id`).
3. Adapter may block on wall-clock (timeout / cancel supported).
4. Validate; inject or fail. Sim time still T.
5. Continue interval processing.

Cancellation: `CancelFlag`. Stale responses: `request_id` mismatch → `StaleResponse`.

## Providers

| Provider | CI | Feature |
|---|---|---|
| `mock` | yes | always |
| `openai_compatible` | no | `live-inference` |

## Failure classification

`ProviderUnavailable`, `Timeout`, `Cancelled`, `MalformedResponse`, `InvalidAction`, `UnsupportedCapability`, `ProviderError`, `RetryExhausted`, `StaleResponse`, `SchemaMismatch`.

## Cancellation guarantees

| Guarantee | Status |
|---|---|
| Cancel before HTTP send | Honored (`Cancelled`) |
| Cancel after response returns | Honored (result discarded as `Cancelled`) |
| Abort in-flight blocking `ureq` socket | **Not supported** |
| Bound total wait | `timeout_ms` on the adapter |

Do not claim mid-request abort for the blocking OpenAI-compatible adapter.
