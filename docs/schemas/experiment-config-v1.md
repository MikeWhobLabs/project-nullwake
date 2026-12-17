# Experiment configuration schema v1.0.0

Format: TOML  
Rust type: `nullwake_sim::config::ExperimentConfig`

M2 adds optional `[[agents]]` without bumping the schema version so M1 configs remain valid.

## Required fields

Unchanged from M1: `schema_version`, `experiment_id`, `engine`, `simulation`, `environment`, `terrain`.

## Optional agents (M2)

```toml
[[agents]]
agent_id = "hiker-1"
initial_x_m = 10.0
initial_y_m = 20.0
initial_orientation_deg = 0.0   # optional, default 0
walk_speed_m_s = 1.0

[[agents.script]]
action_id = "walk-1"
at_unix_seconds = 0
type = "walk_to"
x_m = 60.0
y_m = 20.0

[[agents.script]]
action_id = "stop-1"
at_unix_seconds = 30
type = "stop"

[[agents.script]]
action_id = "wait-1"
at_unix_seconds = 40
type = "wait"
duration_seconds = 20
```

### Optional autonomous policy (M3A)

```toml
[agents.policy]
kind = "goal_seek"
policy_id = "goal_seek"
policy_version = "1.0.0"
goal_x_m = 60.0
goal_y_m = 20.0
goal_tolerance_m = 0.0
first_decision_unix_seconds = 0
```

### Optional external LLM policy (M3B)

```toml
[agents.policy]
kind = "external_llm"
policy_id = "llm_external"
policy_version = "1.0.0"
goal_x_m = 60.0
goal_y_m = 20.0
goal_tolerance_m = 0.0
first_decision_unix_seconds = 0
on_failure = "abort"          # or "fallback_no_action"
max_retries = 0               # max 2

[agents.policy.provider]
type = "mock"                 # or "openai_compatible"
behavior = "navigate"         # mock: navigate|malformed|timeout|unavailable
timeout_ms = 1000
latency_ms = 0                # wall-clock only; does not advance SimClock
```

Absent `policy` → scripted/M2 behavior only.

### Multi-agent (M4A)

Multiple `[[agents]]` entries (≤9). Each may carry its own script and/or policy.
Root key `on_agent_policy_failure`:

- `abort_experiment` (default) — any agent `PolicyFailure` aborts the run
- `isolate_agent` — failed agent stops deciding; peers continue

Duplicate `agent_id` values are rejected.

### Sensing & communication (M4B)

```toml
[communication]
enabled = true
default_latency_seconds = 0   # effective delivery >= send+1 (snapshot barrier)

[[resources]]                 # M4C optional
resource_id = "cache-1"
resource_type = "supply_cache"
x_m = 50.0
y_m = 50.0
initial_quantity = 3
quantity_unit = "ration"
interaction_radius_m = 5.0
observation_radius_m = 20.0   # 0/omit → interaction radius
max_inbox = 16
max_pending_per_agent = 32
inbox_retention_seconds = 3600

[agents.sensing]
enabled = true
radius_m = 10.0               # exact Euclidean; synthetic idealization

[agents.policy]
kind = "informant"            # or location_informed | goal_seek | external_llm
known_x_m = 60.0
known_y_m = 20.0
recipient_id = "agent-b"
first_decision_unix_seconds = 0
```

### Constraints

- At most nine agents (`MAX_AGENTS = 9`)
- Initial position must lie in terrain domain `[0, width_m] × [0, height_m]`
- `walk_speed_m_s > 0`
- Unique non-empty `agent_id` per agent
- `at_unix_seconds` / `first_decision_unix_seconds` within simulation window
- Unique `action_id` values across the experiment
- `openai_compatible` requires the `live-inference` feature at runtime

Put root keys such as `assumptions` before `[table]` headers in hand-written TOML.
