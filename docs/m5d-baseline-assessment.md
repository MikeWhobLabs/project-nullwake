# M5D baseline assessment (Directive 022)

**Baseline:** `6e797868281b7047bd39d9cdd54bbba5c4bc0bfa` (M5C)  
**Tree:** clean  
**Suites:** workspace **255** · HTTP **9** · release OK

## Compatibility

| Topic | Constraint |
|---|---|
| `SemanticWorldHash` | Omit thermal when no objects → legacy hashes |
| Config | `[[thermal_objects]]` default empty |
| Agents | No thermal state attached |
| Movement / weather | No new coupling |

## Event order (planned)

1. `env.advance_to_clock`  
2. Thermal integrate over tick elapsed time (own substeps; independent of agent breakpoints)  
3. Agent/resource interval  
4. Snapshots / checkpoints including thermal when present  

## Model

Lumped capacitance · SI · convection (Newton) · conduction (declared boundary) · radiation (Stefan–Boltzmann) · energy ledger · open-system reservoirs.
