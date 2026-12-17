# External decision output schema v1.0.0

Required JSON from an inference adapter (after optional markdown-fence stripping):

```json
{
  "schema_version": "1.0.0",
  "request_id": "<echo DecisionRequest.request_id>",
  "action": { "type": "none" },
  "rationale": "optional diagnostic string",
  "outcome_hint": "action_requested"
}
```

`action.type`: `none` | `wait` (+ `duration_seconds`) | `walk_to` (+ `x_m`, `y_m`) | `stop`.

`outcome_hint` (optional): `action_requested` | `no_action` | `goal_satisfied` | `goal_unreachable` | `deferred`.

Validated by `nullwake_sim::proposal::validate_proposal` against the observation and domain. Rationale is diagnostic metadata only.
