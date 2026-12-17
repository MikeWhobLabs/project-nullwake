# ADR-0004: M1 environment model scope

**Status:** Accepted  
**Date:** 2026-11-19

## Context

M1 needs a real execution contract without pretending to simulate mountain meteorology or snow mechanics.

## Decision

M1 environment state consists of:

- Synthetic flat terrain grid (local metres, constant elevation)
- Prescribed constant ambient temperature
- Prescribed constant wind speed and direction
- Explicit tick / simulation-time advancement

Explicitly **not** in M1: weather dynamics, CFD, snowpack/fracture, radiative balance, georeferenced DEM import.

## Consequences

- Parameter sensitivity tests only assert that configured fields appear in state as configured.
- Scientific validation against real atmospheric models is a later requirement.
- Historical Dyatlov inputs remain out of scope until M6.
