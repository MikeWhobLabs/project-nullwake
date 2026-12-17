# M6B validation report

**Directive:** 028 (implement) / 029 (numerical & dimensional audit)  
**Baseline HEAD:** `aec5247a5232eddb3a5842817838e08056636a3d` (M6A)  
**Status:** Audited; committed when gate suite green

## Normal-distribution accuracy (Directive 029)

### Root cause of the reported ~1e-6 / ~5e-4 discrepancy

| Reported figure | What it actually was |
|---|---|
| ~1e-6 CDF/pdf | Loose **acceptance tolerance** in early gates (and residual A&S 7.1.26 CDF error ~1e-7 near Φ(1) before the audit) |
| ~5e-4 Φ(1) / CDF∘quantile | Loose **acceptance tolerance** in gates/report — **not** measured Acklam error |

Acklam’s published relative error bound is ~1.15e-9. A&S 7.1.26 erf max |error| ~1.5e-7. The 5e-4 band was never the approximation’s limit.

### Implementation after audit

- CDF: `libm::erf` (IEEE; `f64::erf` still unstable on rustc 1.96)
- Quantile: Acklam rational seed + one Halley step against erf CDF
- Endpoints `p ∈ {0,1}`: **rejected** (mathematically ±∞; no finite stand-in)

### Measured absolute errors vs independent references

| Check | Reference | Measured abs err | Rel err | Acceptance tol |
|---|---|---|---|---|
| CDF(0) | 0.5 | **0** | 0 | 1e-15 |
| CDF(1) | 0.8413447460685429 | **0** | 0 | 1e-15 |
| CDF(−1) | 0.1586552539314571 | **2.776e-17** | ~1.7e-16 | 1e-15 |
| CDF(1.96) | 0.9750021048517795 | **1.110e-16** | ~1.1e-16 | 2e-15 |
| PDF(0) | 0.3989422804014327 | **0** | 0 | 1e-15 |
| Quantile(0.5) | 0 | **0** | — | 1e-12 |
| Quantile(0.975) | 1.959963984540054 | **8.882e-16** | ~4.5e-16 | 1e-12 |
| max CDF∘quantile (11 probs, incl. 1e-8 tails) | identity | **1.110e-16** | — | 1e-12 |

Tolerances are justified by libm erf + Halley polish + f64 limits — not relaxed to pass tests.

## Analytical reference comparisons (other families)

| Family | Check | Reference | Observed abs err | Tol |
|---|---|---|---|---|
| Uniform[2,5] | mean | 3.5 | &lt;1e-12 | 1e-12 |
| Uniform[2,5] | variance | 0.75 | &lt;1e-12 | 1e-12 |
| Uniform[2,5] | pdf(3) | 1/3 | &lt;1e-12 | 1e-12 |
| Uniform | CDF∘quantile | identity | &lt;1e-12 | 1e-12 |
| Triangular[0,1,3] | mean | 4/3 | &lt;1e-12 | 1e-12 |
| Triangular | CDF∘quantile | identity | &lt;1e-8 | 1e-8 |
| Discrete weighted | Σp | 1 | &lt;1e-12 | 1e-12 |
| °C→K (0°C) | 273.15 K | exact offset | &lt;1e-9 | 1e-9 |
| K_diff↔°C_diff | identity | same scale | &lt;1e-15 | 1e-15 |

## Voltage / dimensional correction

| Before | After |
|---|---|
| `QuantityUnit::dimensionless("V")` | `UnitKind::Volt` / `Dimension::ElectricPotential` |

`scale_power`: 0 = quantity, 2 = variance (squared units), −1 = density. Variance is incompatible with the base quantity. Probabilities stay dimensionless; `variance_unit()` refuses probability units.

**Intentional digest change:** CASE-SYN-001-U catalog digest changed solely because voltage models now use Volt and unit metadata includes `scale_power` when nonzero. Evidence content (CASE-SYN-001) unchanged.

## CASE-SYN-001-U

| Field | Value |
|---|---|
| catalog_digest | `fb17c04918c7baba939b4ba63cdf7aa698a88a74000290985e0cbadd6b38a4d7` |
| prior (pre-audit, dimensionless V) | `f393dfb416f496c03b070ff8427cfbd22345b66198ef52ddb14d1f6be26cee60` |
| evidence_catalog_ref | `CASE-SYN-001` (read-only) |
| trust_root | unset |

## Key semantic checks

| Check | Result |
|---|---|
| Unknown ≠ interval/distribution | Pass (exp001) |
| Interval ≠ uniform | Pass (B vs C separate models) |
| Voltage ≠ dimensionless | Pass (exp008) |
| Provenance dep without invented ρ | Pass (exp010) |
| Unknown dep ≠ independence | Pass (exp011) |
| Normal vs positive mass constraint | `DistributionSupportConflict` (exp014); distribution unmodified |
| Variance of sum without dep | `InsufficientDependencyInformation` (exp015) |
| Evidence / physics isolation | Pass (exp019/020) |
| Normal quantile p=0,1 | Err (infinite; no finite lie) |

## Suites

| Suite | Result |
|---|---|
| `gates_m6b` (A–Z / exp001–022 + bench) | **24** passed |
| Workspace (`cargo test --workspace`) | **357** passed, 0 failed |
| HTTP (`--features live-inference --test gates_m3b_http`) | **9** passed |
| Release build | OK |
| Independent normal refs / round-trip / units / deps / isolation | covered in gates_m6b |

## Performance (release bench)

| n models | validate_ms | digest_ms | eval_ms |
|---|---|---|---|
| 10 | 0.031 | 0.080 | 0.0002 |
| 100 | 0.150 | 0.393 | 0.002 |
| 1000 | 0.803 | 1.163 | 0.025 |

## Limitations

- No Monte Carlo / ensembles / historical ingestion / Bayesian updating (M6C+)
- No truncated normal family — support conflicts reported, not clipped
- No copulas; correlation ≠ complete joint
- Ordinary f64 interval ops are **not** formally verified outward-rounded enclosures
- Extreme tails beyond ~1e-300 may underflow Acklam’s lower branch (rejected if nonfinite)
- Ampere / full SI base set not modeled beyond Volt as a named derived dimension

## M6C

Do not begin. Prerequisites: explicit evidence↔parameter binding contract, sampling/ensemble design, truncated distributions if needed.
