# M4D — Integrated Causal Experiments

**Status:** Complete (baseline locked)  
**Baseline tip:** `8f872a8` (M4C)  
**ADR:** [ADR-0011](../adr/ADR-0011-integrated-causal-experiments.md)

## Scope

Compose messaging, navigation, and shared-resource acquisition into a matched 2×2 factorial (communication × supply) under one `cache_expedition` policy. Produce descriptive causal contrasts. Prove replay and authenticated tamper detection on the integrated path.

**Out:** new physics, physiology, collisions, trust/leadership, historical reconstruction, M4E.

## Factorial cells

| Cell | Config | Comms | Supply |
|---|---|---|---|
| A | `m4d_factor_a.toml` | off | 1 |
| B | `m4d_factor_b.toml` | on | 1 |
| C | `m4d_factor_c.toml` | off | 2 |
| D | `m4d_factor_d.toml` | on | 2 |

Sensitivity: `m4d_exp005_latency.toml` (latency held out of primary factorial).

## Gates A–R

See `docs/validation/m4d-validation-report.md` and `crates/nullwake-sim/tests/gates_m4d.rs`.
