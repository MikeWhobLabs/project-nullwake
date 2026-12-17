# Simulation output schema

Current writer version: **1.2.0** (reads 1.0.0–1.2.0)

Format: JSON (`result.json`)  
Rust type: `nullwake_sim::output::RunBundle`

## Bundle

| Field | Semantic? | Notes |
|---|---|---|
| `schema_version` | yes | `"1.2.0"` |
| `metadata.*` | **no** | Wall-clock start, host, output path |
| `config` | yes | Effective configuration |
| `result` | yes | Compared by `nullwake compare` |

## Result additions

| Field | Since | Notes |
|---|---|---|
| `agents[]` | 1.1.0 | Initial/final state, trajectory, observations, per-agent hash |
| `scripted_actions[]` | 1.1.0 | Normalized action stream with `script_index` |
| `action_events[]` | 1.1.0 | Accepted/rejected/started/progress/completed/interrupted/incomplete |
| `decision_log[]` | 1.2.0 | M3A policy decisions |
| `final_state_hash` | 1.1.0 | SHA-256 over `{ environment, agents }` |

## Compare rule

`nullwake compare` compares `result` only, including agent trajectories and action events.
