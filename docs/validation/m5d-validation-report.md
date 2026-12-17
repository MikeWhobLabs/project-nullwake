# M5D validation report

**Directive:** 023 (hardening audit of 022)  
**Baseline HEAD:** `6e797868281b7047bd39d9cdd54bbba5c4bc0bfa` (M5C)  
**Status:** Independently validated and ready to commit

## Suites (Directive 023)

| Suite | Result |
|---|---|
| Workspace tests | **281** passed (0 failed) |
| `gates_m5d` | **22** passed (gates A–V coverage + 5 hardening) |
| Thermal unit tests | **4** passed |
| Feature-gated HTTP | **9** passed (`--test-threads=1`) |
| Release build | OK |

## Compatibility

| Config | Hash |
|---|---|
| `synthetic_agent_walk.toml` | `913f1090…6440` (unchanged) |
| `m5d_exp001_convective_cooling.toml` | `90ad4360…7841` |

## 1. Analytical combined-mechanism error

Exact path `exact_exponential_combined_linear` for conv+cond, radiation off, constant ambient.

| Check | Result |
|---|---|
| Abs err vs `T_eq+(T0−T_eq)exp(−Kt/C)` across H/G ratios | ≤ **1e-9 K** |
| Zero-G limit ≡ convection exact | ≤ 1e-12 K (unit) |
| Zero-H limit ≡ conduction exact | ≤ 1e-12 K (unit) |
| `ΣQ` vs `C ΔT` | ≤ 1e-6 J |
| Mechanism `Q` vs closed-form integrals | ≤ 1e-6 J |

## 2. Radiation validation

| Approach | Result |
|---|---|
| Refined RK4 convergence (Exp 007 / 012) | abs err < 1e-4 K / < 0.05 K |
| Independent Heun (improved Euler) reference | abs err < **5e-4 K** (60 s) |
| Flow higher→lower effective T | net `Q_rad < 0` when `T > T_rad` |
| Equal object / radiative boundary | `|Q_rad| < 1e-9 J` |
| Zero emissivity | `ΔT = 0`, `|Q_rad| = 0` |
| Extreme stiff / coarse step | explicit `Validation` error; no clamp to fake T |

**Method docs:** ADR-0015 (RK4 stage weights, `sample_time_floor`, no adaptive control).

## 3. Energy-ledger accuracy

| Kind | Result |
|---|---|
| Algebraic residual `(ΔU − ΣQ)` at every interval | ≤ 1e-4 J (exact paths); RK4 truncation-scale |
| Independent linear `Q` vs analytical integrals | ≤ 1e-6 J |
| Linear identity `ΣQ = C (T_f − T_i)` | ≤ 1e-6 J |
| RK4 stage weighting | single accumulation; no double-count |

Open-system: boundary reservoirs not ledgered.

## 4. Temporal sampling

| Finding | Detail |
|---|---|
| Authoritative timestamps | Major clock `(from, to]`; thermal independent of agent breakpoints |
| RK4 stages | Sample ambient at stage times via `sample_time_floor` (integer Unix s) |
| Weather API | `i64` only; fractional stage times floored into `[from, to]` |
| Time-varying ambient vs fine step | err < 0.25 K (harden) / < 0.5 K (Exp 009) |
| Unrelated agent subdivision | constant-ambient ΔT ≤ 1e-8 K |
| Zero-duration | `hold`; `Q = 0` (no duplicate transfers) |

## 5. Thermal tamper / replay

| Tamper | Outcome |
|---|---|
| Mass / capacitance / initial T / coeffs (re-run) | `config_digest` and world hash change |
| Recorded object T / ledger Q / config_digest in snapshot | `verify_thermal_world_manifest` **fails** |
| Fresh re-run | recomputes T; matches prior live hash |
| Legacy walk (no thermal) | hash unchanged |

Digest change under different inputs ≠ authenticated verification failure on a tampered recorded payload — both covered.

## 6. Gate coverage (Directive 022 A–V)

Gates A–V covered by `gates_m5d` tests (some combined). Hardening tests add analytical combined, Heun radiation, ledger independence, temporal sampling, authenticated thermal tamper, extreme/failure behaviour.

## Limitations

Lumped Biot assumption unverified for real geometries; constant `h`; synthetic contact/radiative reservoirs; integer-second ambient sampling; fixed-substep RK4 (no adaptive tolerance enforcement beyond config fields); no physiology.

## M5E

Do not begin. Any agent thermal exposure needs a separate physiology ADR.
