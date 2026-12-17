# M5B baseline assessment (Directive 018)

**Baseline:** `1063e5266ae212d0838876a842e3a25236696443` (M5A)  
**Tree:** clean at assessment  
**Suites:** workspace **205** pass · HTTP **9** pass · release OK

## Current environment assumptions

| Topic | State |
|---|---|
| Temperature | Constant `ambient_temperature_c` → Kelvin |
| Wind | Constant speed + meteorological direction (from) |
| Evolution | `EnvironmentState.advance_to_clock` updates tick/time only |
| Observations | Same ambient scalars for all agents (global constants) |
| Hash | `EnvironmentState` (incl. ambient + terrain) in `final_state_hash` |

## Compatibility risks

1. Adding weather into `EnvironmentState` serialization changes hashes unless optional and omitted for legacy.
2. Observation ambient currently global — local sampling must preserve schema fields without exposing grids.
3. Wind direction for calm must be explicit in `EnvSample`; observation scalars stay compatible.
4. Must not couple weather to movement/energy.
5. Coordinate reference must match terrain local Cartesian.

## Approach

- Independent `EnvField` sampler `(x,y,t)` → sample; no mutation of world by query.
- Legacy: no `weather` block → constant field from existing ambient params; `EnvironmentState` shape unchanged.
- Optional weather models under versioned schema; digests in config + field state.
- Observations: local sample only when field present; still ambient scalars, no grid leak.
