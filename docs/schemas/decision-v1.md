# Decision event schema v1.2.0

Rust: `nullwake_sim::decision::DecisionRecord`

## Fields

| Field | Role |
|---|---|
| `sim_unix_seconds` | When the policy ran and declared its outcome (including `GoalSatisfied`) |
| `physical_event_unix_seconds` | When the resolver emitted the relevant Completed/Rejected, if any |
| `policy_observation_unix_seconds` | When the policy first observed that physical event |
| `agent_id`, `policy_id`, `policy_version` | Identity |
| `observation` / `observation_digest` | Bounded observation snapshot + content hash |
| `available_actions`, `selected_action`, `outcome`, `rationale` | Decision payload |
| `decision_index` | Contiguous per-agent index from 0 |
| `order_key` | Global total order across all agents (ADR-0008) |
| `inference` | Optional provenance (provider, model, prompts, digests, latency, tokens, validation, request_id) |

Emitted in `result.decision_log` (output schema `1.2.0`), sorted by `order_key`.

## Manifest

`DecisionLogManifest` fingerprints an entire log (`log_digest`, `decision_count`, sorted `agent_ids`). Structural validity ≠ matching a trusted manifest. Authenticated replay also rejects cross-agent identity swaps and reordered simultaneous decisions.
