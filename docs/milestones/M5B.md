# M5B — Spatial and Temporal Environmental Fields

**Status:** Complete (baseline locked)  
**Baseline tip:** `1063e52` (M5A)  
**ADR:** [ADR-0013](../adr/ADR-0013-environmental-fields.md)

## Scope

Deterministic air-temperature and wind fields over `(x,y,t)` with analytical + gridded models, units/wind conventions, provenance, observation isolation.

**Out:** weather-dependent movement, heat transfer, snow, turbulence, terrain shielding, historical weather, M5C.

## Gates A–T

See `docs/validation/m5b-validation-report.md` and `crates/nullwake-sim/tests/gates_m5b.rs`.
