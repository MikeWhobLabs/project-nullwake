# Distribution schema v1

Families: `uniform`, `triangular`, `normal`, `discrete_weighted`.

Tolerances:

- Probability sum: `1e-12`
- Normal CDF abs vs reference: `1e-15` (`libm::erf`)
- Normal quantile abs vs reference: `1e-12` (Acklam + Halley)
- Normal CDF∘quantile round-trip: `1e-12` (measured ~1e-16 on audited probs)

Normal support is unbounded. Quantile at `p ∈ {0,1}` is infinite and **rejected**. Physical bounds are modeling conflicts (`DistributionSupportConflict`), not silent clips.
