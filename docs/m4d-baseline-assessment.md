# M4D baseline assessment (Directive 014)

**Baseline:** `8f872a8d6d805783c4d4df2f5b2d2662886730b0` (M4C locked)  
**Tree:** clean at assessment  
**Suites:** workspace 166 pass · HTTP 9 pass · release OK (post-M4C tip)

## Prerequisites satisfied

- ADR-0008 snapshot barrier
- ADR-0009 messaging (send+1 min delay)
- ADR-0010 resource arbitration + conservation

## Architectural notes before M4D code

| Topic | Approach |
|---|---|
| Policy composition | Finite-state `cache_expedition` over existing send/walk/acquire actions — not a general BT |
| Same policy all cells | Config differs only by optional known coords / share_with; experiment toggles comms + supply |
| B information isolation | No known coords; sensing off; cache `observation_radius` local so distant B cannot discover |
| Decision provenance | Optional `policy_phase` on decision records (schema 1.3.0) |
| Causal report | Descriptive factorial contrasts; no p-values |
| Scheduling | Preserve message-delivery decision trigger; acquire follow-up at T+1; completion scheduling |

## Out of scope

New physics, physiology, collisions, trust/social models, historical reconstruction.
