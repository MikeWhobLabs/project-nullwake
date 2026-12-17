# ADR-0015: Physical heat transfer and thermal-energy accounting (M5D)

**Status:** Accepted  
**Date:** 2026-11-19  
**Depends on:** ADR-0012, ADR-0013, ADR-0014  
**Baseline:** `6e79786` (M5C)

## Context

Nullwake needs a first physical coupling between environmental temperature fields and object thermal state. This milestone is heat-transfer correctness for **passive reference objects**, not human survival modeling.

## Decision

### Lumped capacitance

Each thermal object is a well-mixed lump with uniform temperature `T`, mass `m`, specific heat `c`, capacitance `C = m c`.

Assumption: Biot number small enough that internal gradients are neglected. This is **not** verified for arbitrary geometries; configs must document synthetic intent.

### SI units and sign convention

Temperatures in kelvin internally; config accepts Celsius. Positive heat flow = energy **entering** the object. Internal energy relative to 0 K: `U = C T` so `ΔU = C ΔT`.

### Mechanisms

| Mechanism | Rate (W) | Notes |
|---|---|---|
| Convection | `h A (T_air − T)` | Constant `h`; wind sampled for provenance only |
| Conduction | `G (T_boundary − T)` | Declared synthetic reservoir; not terrain-derived |
| Radiation | `ε σ A (T_rad⁴ − T⁴)` | Single effective radiative reservoir; σ = 5.670374419×10⁻⁸ |

Areas are mechanism-specific to avoid silent double-counting unless the config intentionally enables multiple mechanisms.

### Integration

| Case | Method |
|---|---|
| Convection-only + constant ambient | Exact exponential |
| Conduction-only | Exact exponential |
| Conv+cond, radiation off, constant ambient | Exact linear two-reservoir: `K=H+G`, `T_eq=(H T_air+G T_b)/K`, `T(t)=T_eq+(T0−T_eq)exp(−Kt/C)` |
| Otherwise (radiation and/or time-varying ambient) | Classical RK4, fixed substeps |

**Step-size policy:** `n = min(max_substeps, max(1, ceil(10·Δt)))` per major interval. No adaptive step control in M5D; refine via `max_substeps` / shorter major ticks.

**Ambient sampling:** Weather APIs accept integer Unix seconds only. Each RK4 stage samples via `sample_time_floor(from, to, stage_offset)` — documented integer-second approximation. No fractional simulation clock.

**Error control:** Nonfinite or `T ≤ 0 K` aborts with `Validation` (no silent clamp). Multi-object interval updates are atomic: failure commits nothing for that interval.

**Validity limits:** Requires `C > 0`, coefficients finite and non-negative, emissivity in `[0,1]`, reservoir/object temperatures `> 0 K` at config time. Stiff radiation with too-coarse substeps fails explicitly.

Thermal advances once per major clock step over elapsed time — **independent of agent event breakpoints**.

### Energy ledger

Per interval: `Q_conv`, `Q_cond`, `Q_rad` from the same numerical method as `T` (exact closed-form transfers or RK4-weighted powers). Residual: `(U_end − U_start) − ΣQ`.

Linear exact paths satisfy `ΣQ = C ΔT` algebraically. Mechanism transfers are not double-counted across RK4 stages (single weighted accumulation per substep).

Open system: boundary reservoirs are prescribed and do not store ledger energy.

### Hashing / replay

Empty `thermal_objects` omits thermal from `SemanticWorldHash` → legacy physical hashes unchanged. Thermal configs change `config_digest` and thermal-inclusive world hashes.

`ThermalWorldManifest` authenticates recomputed object+ledger payloads (digest always recomputed with embedded `state_digest` cleared). Tampered recorded temperatures/ledgers/config digests fail verification. Live re-runs recompute physics; recorded output temperatures are not accepted as truth.

### Independent validation references

- Linear conv+cond: closed-form `T(t)` and `Q` integrals
- Radiation: refined RK4 convergence + independent Heun (improved Euler) reference
- Time-varying ambient: coarse vs fine major-step comparison under integer-second sampling

### Non-goals / scientific limitations

- No human body temperature, hypothermia, frostbite, metabolism, clothing, sweating
- No snow/shelter models
- No weather→walking-speed coupling
- No automatic terrain soil conductivity
- No multi-node FEM / internal gradients
- Integer-second ambient sampling bounds time-varying accuracy
- M5D cannot predict survival or Dyatlov Pass physiology

## Consequences

M5E may add agent-coupled thermal exposure only with explicit physiology ADRs. Do not treat M5D temperatures as body core temperatures.
