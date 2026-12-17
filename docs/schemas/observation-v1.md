# Observation schema v1.3.0

Rust: `nullwake_sim::observation::AgentObservation`

| Field | Notes |
|---|---|
| `schema_version` | `"1.3.0"` |
| `sim_unix_seconds` | Decision/snapshot time |
| `agent_id` | Self only |
| `self_position` / orientation / movement_status | Local self-state |
| `position_knowledge` | `direct_observation` in synthetic mode |
| ambient wind/temp | Locally exposed prescribed fields |
| `goals[]` | This agent's known goals |
| `available_actions[]` | `wait`, `walk_to`, `stop`, optional `send_message`, optional `acquire_resource` |
| `last_action_outcome` | Remembered completion/rejection for **this** agent |
| `peers[]` | M4B: peer id, position, movement_status, timestamp, distance (sensing on) |
| `inbox[]` | M4B: delivered messages only (communication on) |
| `resources[]` | M4C: visible resource id, position, type, available qty, timestamp, distance |
| `last_resource_outcome` | M4C: prior allocation result for this agent (if any) |

**Assumption:** Synthetic modes grant perfect local position awareness. Sensing / observation radii are idealized Euclidean — not human visibility.

## Isolation

Must not include peer goals, peer policies, undelivered messages, pending acquisition requests, future allocations, or hidden environment state. Peers, inbox, and resources come from the pre-decision snapshot (ADR-0008 / ADR-0009 / ADR-0010).
