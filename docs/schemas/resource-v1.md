# Resource schema v1.0.0

Rust: `nullwake_sim::resource::{ResourceEntity, ResourceEvent, ResourceWorldState}`

## Resource entity

| Field | Role |
|---|---|
| `resource_id` | Stable identity |
| `resource_type` | `supply_cache` (M4C) |
| `position` | Stationary coordinates |
| `initial_quantity` / `available_quantity` | Discrete indivisible units |
| `quantity_unit` | Unit label (e.g. `ration`) |
| `interaction_radius_m` | Acquisition proximity |
| `observation_radius_m` | Visibility (defaults to interaction if unset/0) |

## Conservation

`initial_quantity = available_quantity + sum(agent_allocations)` for each resource.

## Events

`ResourceEvent` records request/allocation/rejection with arbitration order and before/after quantities. Schema `1.0.0`.

## Arbitration

Ascending `(agent_id, resource_id)` — artificial tie-break (ADR-0010).
