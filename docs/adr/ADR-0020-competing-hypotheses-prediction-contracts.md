# ADR-0020: Competing hypotheses, prediction contracts, and evidence compatibility (M6D)

**Status:** Accepted (Directive 032; integrity audit Directive 033)  
**Date:** 2026-11-20  
**Depends on:** ADR-0017 (M6A), ADR-0018 (M6B), ADR-0019 (M6C)  
**Baseline:** `517cab2` (M6C)

## Context

M6A–M6C provide evidence provenance, quantitative uncertainty, and reviewed parameter ensembles. Reconstruction work needs an explicit layer that compares competing explanatory models through testable predictions without ranking them by fabricated credibility or historical probability.

## Decision

### Architecture

```
Evidence Catalog
    → Hypothesis Definition
    → Prediction Contract
    → Explicit Simulator/Observation Binding
    → Simulated Prediction (optional)
    → Evidence Compatibility Evaluation
    → Comparison Report
```

Evidence and hypotheses are separate inputs. A hypothesis may reference evidence; it must not mutate the evidence catalog. A simulated prediction is not evidence.

### Hypothesis records

Versioned hypotheses declare mechanism, assumptions, executability (`FullyExecutable` | `PartiallyExecutable` | `AuthoredOnly` | `Unsupported`), and lifecycle status (`proposed` | `prediction_locked` | `under_evaluation` | `revised` | `withdrawn`). Status describes lifecycle, not truth.

Unsupported mechanisms (e.g. electrical-circuit failure) may carry authored predictions but must not claim engine calculation.

### Prediction contracts

Typed, operationally testable predictions: numeric, interval, categorical, event occurrence/absence/order, or explicitly unresolved. Negative predictions require defined observational/temporal scope. Absence of documentation is not proof of non-occurrence.

### Locking and revision

Prediction sets lock with digests and analysis snapshot IDs. Locked sets are immutable in place; revisions create new versions marked `revised_post_hoc` or `retrospective`. An evaluation must not upgrade retrospective predictions to prospective. Local lock+digest establishes snapshot consistency only — not authenticated analyst blindness.

### Bindings

Allowlisted extractors map predictions to authoritative simulation outputs (resource quantities, allocation events, etc.). Unknown fields are rejected. Zero allocation does not imply an acquisition attempt.

### Compatibility

Outcomes: `compatible` | `incompatible` | `partially_compatible` | `not_tested` | `insufficient_context` | `not_comparable` | `unsupported_model`.

Compatible ≠ true. Incompatible is conditional on model, assumptions, and comparator validity. Missing evidence ≠ negative evidence. Dependent quotations ≠ independent corroboration. Conflicting testimony remains visible without automatic winners.

### Discriminating observations

Deterministic comparison of prediction contracts identifies observables where hypotheses disagree. Statuses: potentially discriminating / currently testable / unavailable / insufficiently modeled. No fabricated utility scores.

### Model flexibility

Assumption ledgers report fixed, shared, adjustable, and post-hoc parameters descriptively. No Occam score or credibility percentage.

### Uncertainty and numerics

Reuse M6B/M6C designs. Unweighted sweeps produce no likelihoods. Clock quantization and agent-ID arbitration artifacts are flagged; they are not physical evidence of cause. Authoritative clock/arbitration semantics are unchanged.

### Integrity

Comparison reports and catalogs carry digests. Tampering covered by a retained manifest fails verification. Self-consistent recomputation ≠ authenticated trust. Authoritative predictions/comparisons are recomputed, not trusted as stored verdicts.

### Evidence independence (Directive 033)

Synthetic acquisition-log evidence is independently authored in the evidence catalog — not copied from the hypothesis simulation under evaluation. The same evidence snapshot is applied to both hypotheses. Hypothesis evaluation order is canonicalized (sorted IDs) so digests and per-hypothesis compatibility are order-invariant. Fixture independence is a controlled synthetic-test property, not proof of authenticity or blinded authorship.

### Comparison scope

Resource identity, subject/agent, temporal window, and observable kind are checked before predicate evaluation. Wrong resource or out-of-window events → `not_comparable` (not contradiction). Empty-cache does not imply acquisition. Missing acquisition log → `not_tested` (not proof of non-occurrence). Successful allocation is a distinct observable from acquisition attempt. A single incompatible prediction is recorded as conditional; it is not a global falsification of the hypothesis.

### Prediction locking limitation

Local lock+digest establishes snapshot consistency only. Without an authenticated external timestamp or review root, the system cannot prove prior ignorance of withheld evidence.

## Consequences

CLI: `nullwake hypothesis …`. Gates: `gates_m6d` (exp001–030 + audit). Do not begin M6E without a directive. No Bayesian hypothesis ranking, witness credibility scores, historical Dyatlov ingestion, or new physics.
