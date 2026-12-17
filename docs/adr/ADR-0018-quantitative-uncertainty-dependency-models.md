# ADR-0018: Quantitative uncertainty and dependency models (M6B)

**Status:** Accepted (Directive 029 numerical/dimensional audit)  
**Date:** 2026-11-20  
**Depends on:** ADR-0017 (M6A)  
**Baseline:** `aec5247` (M6A)

## Context

M6A preserves what records establish without inventing confidence. Reconstruction still needs explicit mathematical representations of possibility and probability — without silently converting evidence into simulator parameters or inventing independence.

## Decision

### Domain separation

`nullwake_sim::uncertainty` is separate from evidence storage and authoritative physics.

Distinct concepts: evidence uncertainty, parameter uncertainty, probability model, model uncertainty, numerical error. No shared generic confidence field. Solver tolerance ≠ evidence uncertainty.

### Possibility versus probability

| Representation | Meaning |
|---|---|
| Unknown | No justified value/range; no sampling; no default |
| Bounded interval | Possibility only — **not** uniform |
| Explicit distribution | Chosen family + parameters + justification |
| Unweighted alternatives | Possibilities without equal-probability assumption |
| Weighted discrete | Explicit probabilities (sum to 1 or recorded normalization) |
| Model alternatives | Named competing models; no averaging/ranking |

### Classifications

`epistemic` / `aleatory` / `mixed` / `unspecified` describe interpretation intent. They never supply missing distribution parameters.

### Units

Dimensions: time, length, absolute temperature, temperature difference, speed, mass, **electric potential (volt)**, dimensionless.

Absolute °C↔K uses offset (`Kelvin::from_celsius`), not pure multiply. Temperature *differences* (°C_diff ↔ K_diff) share scale (identity). Voltage is never dimensionless `"V"`.

`QuantityUnit.scale_power`: `0` quantity, `2` variance (squared units), `−1` density. Std-dev shares the base quantity unit. Probabilities remain dimensionless. Incompatible operations fail explicitly.

### Distributions (deterministic evaluation)

Uniform, triangular, normal (unbounded support), discrete weighted. CDF via `libm::erf`; quantile via Acklam + one Halley polish. No Monte Carlo. Truncation is not implicit. Normal quantile at `p∈{0,1}` rejected (infinite).

Measured normal abs errors vs independent refs: CDF/PDF ~0–1e-16; Quantile(0.975) ~9e-16; max CDF∘quantile round-trip ~1e-16 (see `docs/validation/m6b-validation-report.md`).

Ordinary f64 interval ops are **not** claimed as outward-rounded verified enclosures.

### Dependencies

Provenance dependency ≠ statistical dependence ≠ deterministic transform ≠ unknown. Default: unknown, never independent. Shared source does not invent ρ. Correlation declarations require interpretation assumptions; a correlation matrix does not fully specify a joint for arbitrary marginals. Pairwise + optional PSD matrix check; no copulas.

### Transforms

Affine, unit conversion, interval sum/difference. Variance of sum refuses unknown covariance (not treated as zero). Affine of normal/uniform supported.

### Constraints

Evaluate assignments and model supports. Distribution mass outside physical bounds → `DistributionSupportConflict` — never silent truncation.

### Provenance

Every probability model requires `assumption_justification`. Hypothetical flag. Revisions retain originals. Digests over canonical JSON. Integrity ≠ authenticity (`trust_root` unset for synthetic).

### Evidence / physics isolation

May reference M6A evidence IDs. Must not mutate evidence, reclassify claims, or alter physical hashes. Future binding (M6C) is a separate explicit contract — not implemented.

## Consequences

CLI: `nullwake uncertainty …`. Fixture `CASE-SYN-001-U`. Do not begin M6C without a directive.
