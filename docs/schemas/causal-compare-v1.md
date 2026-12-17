# Causal compare report schema v1.0.0

Rust: `nullwake_sim::causal::CausalCompareReport`

Descriptive factorial comparison for deterministic synthetic experiments. **Not** statistical inference — no p-values or confidence intervals.

## Top-level

| Field | Role |
|---|---|
| `schema_version` | `1.0.0` |
| `conditions` | Per-cell `ConditionMetrics` (A/B/C/D) |
| `contrasts` | Numeric factorial contrasts |
| `changed_variables` / `held_constant` | Counterfactual discipline |
| `modeled_mechanisms` / `absent_mechanisms` | Scope boundaries |
| `supported_conclusions` / `unsupported_conclusions` | Claim hygiene |
| `interpretation` | Short human-readable summary |

## Contrast

For numeric outcome Y: interaction = `(Y_D − Y_C) − (Y_B − Y_A)` plus simple deltas at each supply/comms margin.

## Condition metrics

Per agent: initial knowledge, information received/time, decisions, travel, arrival, acquire attempts/outcomes, phase hint.  
Group: allocations, remaining supply, contention counts, digests (config, decisions, messages, resources), `final_state_hash`.
