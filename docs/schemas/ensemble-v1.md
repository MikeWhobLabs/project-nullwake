# Ensemble schema v1

`EnsembleSpec` + `ScenarioDesign` modes: deterministic_set, bounded_sweep, factorial, probability_weighted, structural_exploration.

`EnsembleReport` / `EnsembleManifest` digests are order-independent (records sorted by scenario_id).

Probability summaries require `ProbabilityWeighted` and zero silent exclusions with renormalization forbidden.
