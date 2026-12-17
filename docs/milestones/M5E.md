# M5E — Integrated Environmental Validation

**Status:** Complete (Directive 025 validated)  
**Baseline:** `3ca6346` (M5D)

## In scope

Compose terrain, weather, surface movement, passive thermal, multi-agent events; measure numerical error budgets; enforce coupling non-effects; weather half-open boundary semantics.

## Out of scope

Physiology, clothing, snow, weather→speed, wind→h, agent-mounted thermal objects, GIS, M6.

## Validation

`docs/validation/m5e-validation-report.md`, `docs/validation/m5e-error-budget.json`, `cargo test -p nullwake-sim --test gates_m5e`.
