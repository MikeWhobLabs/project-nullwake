# ADR-0011: Integrated causal experiments and policy composition (M4D)

**Status:** Accepted  
**Date:** 2026-11-19  
**Depends on:** ADR-0008, ADR-0009, ADR-0010  
**Baseline:** `8f872a8` (M4C)

## Context

M4A–M4C provide isolation, messaging, and shared-resource contention as separate mechanisms. M4D must show they compose into controlled experiments with measurable causal contrasts — without new physics or social models.

## Decision

### Policy composition

Introduce `cache_expedition`: a finite-state controller over existing actions (`SendMessage`, `WalkTo`, `AcquireResource`).

Phases: `seeking_information` → `navigating` → `acquiring` → `completed` | `blocked`.

Priority when multiple actions are available:

1. Recognize terminal acquire outcomes  
2. Share known location once (if configured + communication available)  
3. Acquire at destination  
4. Walk toward destination  
5. Seek information (inbox / locally observed resources) or wait  

Destinations come only from configured known coordinates (informed agents), delivered `location_report` messages, or locally observed resources. No hardcoded experiment coordinates inside the policy. Not a model of human psychology.

### Factorial design

Matched 2×2: communication × initial supply (1 vs 2). Same policy implementation and versions in all cells. Sensing disabled; cache observation radius local so distant uninformed agents cannot discover the cache without communication.

### Causal comparison

`CausalCompareReport` records per-agent and group metrics plus descriptive contrasts:

`(Y_D - Y_C) - (Y_B - Y_A)`

No p-values or confidence intervals. Counterfactual discipline fields list changed/held variables, modeled/absent mechanisms, and supported/unsupported conclusions.

### Scheduling

Preserve existing rules: message delivery may schedule a recipient decision at delivery time; acquire follow-up at T+1; walk completion scheduling when configured. No new zero-time loops.

## Consequences

- Communication-off cells do not leak cache coordinates to uninformed agents.  
- Communication-on cells demonstrate information transfer and enable B acquisition when supply permits.  
- Conservation and ADR-0010 arbitration remain authoritative.  
- Contrasts are synthetic mechanism measurements only — not human behavioral claims.
