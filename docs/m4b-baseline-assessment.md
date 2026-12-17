# M4B baseline assessment

**Baseline commit:** `5bb7d8e02c1f4f11b5cfafcd8badf387906163df`  
**Working tree at assessment:** clean  
**Verification:** 112 workspace + 9 HTTP + release OK  
**Date:** 2026-11-19

## Preserved guarantees

- M4A pre-decision snapshot (ADR-0008)
- Self-only private policy state
- Sequential inference
- Single-agent configs remain valid

## Conflicts resolved

| Topic | Resolution |
|---|---|
| Same-T message visibility | Outbox flush after decision batch; latency 0 → min delay send+1 (not instant) |
| End-of-window pending | Explicit `UndeliveredAtEnd` (Directive 011) |
| Identity digests | CompareReport: physical / config / decision / message |
| Peer data source | Snapshot kinematics only |
| Knowledge transfer | Explicit `location_report` inbox; never config telepathy for B |
