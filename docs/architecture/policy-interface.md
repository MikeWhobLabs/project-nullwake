# Policy interface (M3A–M4D)

```text
AgentPolicy::decide(observation, context) -> Result<PolicyDecision>
```

- `observation`: immutable bounded **self** view (`docs/schemas/observation-v1.md`)
- `context`: per-agent decision index, sim time, tick, zero-time guard counters
- `PolicyDecision`: outcome, optional action request, rationale, optional next decision time, optional `inference` provenance

Policies must not mutate authoritative state. Injected actions enter `ActionResolver` like scripted actions. Each controller owns private policy state; a failure in one agent does not mutate another's memory (see `on_agent_policy_failure` in ADR-0008).

## Implementations

| Policy | Source of decisions |
|---|---|
| `GoalSeekingPolicy` | Deterministic local logic |
| `LlmAgentPolicy` | External `InferenceAdapter` (mock / OpenAI-compatible) |
| `ReplayPolicy` | Previously recorded validated actions |
| `CacheExpeditionPolicy` | Finite-state composition of send / walk / acquire (M4D) |

## Cache expedition composition (M4D)

Small FSM — not a general behavior tree. Phases: seeking → navigating → acquiring → completed | blocked.

Deterministic priority when multiple actions are available: terminal outcomes, share known location once, acquire, walk, seek/wait. Destination comes only from configured known coordinates, delivered `location_report`, or locally observed resources. No hardcoded experiment coordinates in the policy body. Phase is recorded in decision `rationale` as `phase=…`. Synthetic controller; not a claim of human psychology (ADR-0011).

## External path (M3B+)

See `docs/architecture/inference-adapter.md` and ADR-0007. Multi-agent inference is sequential by ascending `agent_id` (ADR-0008). Intelligence proposes; physics disposes; evidence (manifest) decides authenticity.
