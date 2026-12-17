# ADR-0019: Reviewed parameter binding, reproducible ensembles, and sensitivity (M6C)

**Status:** Accepted (Directive 031 sampling integrity audit)  
**Date:** 2026-11-20  
**Depends on:** ADR-0017 (M6A), ADR-0018 (M6B)  
**Baseline:** `121a9c1` (M6B)

## Context

M6B provides explicit uncertainty models without binding them to simulator parameters. Reconstruction experiments need a controlled bridge that preserves epistemic boundaries: evidence ≠ assumed model ≠ simulation outcome.

## Decision

### Pipeline

`Evidence → Uncertainty Model → Reviewed Binding → Scenario Assignment → Validated Config → Authoritative Run → Outcome → Sensitivity Report`

Each step carries digests. The ensemble layer never mutates physics mid-run; it constructs validated `ExperimentConfig` values and calls `SimulationEngine`.

### Allowlisted targets (default-deny)

| Target | Config field |
|---|---|
| `resource_cache_x/y` | `[[resources]].x_m/y_m` |
| `agent_walk_speed` | `[[agents]].walk_speed_m_s` |
| `resource_initial_quantity` | `[[resources]].initial_quantity` |
| `ambient_temperature_c` | `[environment].ambient_temperature_c` |
| `agent_known_cache_x/y` | `cache_expedition` known coords |

No free-form path mutation. Unreviewed bindings cannot execute. Review claims may lack authentication trust roots — disclosed, not fabricated.

### Atomic binding groups

Cache relocation + informed-agent knowledge apply together. Uninformed agents do not receive privileged coordinates.

### Scenario designs

| Mode | Probability interpretation |
|---|---|
| Deterministic set / bounded sweep / factorial | **None** |
| Structural exploration (Cartesian under unknown dependence) | **None** — labeled structural |
| Probability-weighted | Only with explicit joint model |

Intervals never become uniforms. Unknown dependence ≠ independence. Pairwise correlation ≠ joint.

### RNG (`chacha8-domain-v2`)

Domain-separated ChaCha8 seeds from SHA-256 of `(algo, master_seed, ensemble_id, sample_index, stream_id, draw_index)`.

**v1 defect:** `(k+0.5)/2^53` rounds to exactly `1.0` at `k=2^53−1`.  
**v2 fix:** construct f64 in `(1,2)` with forced nonzero mantissa LSB, subtract 1 → strict `(0,1)`. No clamp, no retry.

Stream IDs are binding IDs (sorted). Adding an independent parameter does not change existing streams. Reproducibility only — not cryptographic authentication. Assignment digests are version-scoped (v1 ≠ v2).

Inverse-CDF sampling via M6B quantiles. Normal endpoints rejected. Support conflicts refuse sampling (no silent truncation).

### Failure accounting

Fail-fast or collect-errors. Failed scenarios remain visible. No silent renormalization of probability weights.

### Sensitivity

OFAT, forward finite differences, 2×2 factorial contrasts (−1/+1 coding), categorical transitions, observed robustness regions, clock-quantization findings. Sensitivity ≠ probability ≠ evidence compatibility.

### Isolation

Does not modify M6A evidence or M6B catalogs' semantics. Legacy physics configs remain unchanged when ensemble features are unused.

## Consequences

CLI: `nullwake ensemble …`. Gates: `gates_m6c`. Do not begin M6D without a directive.
