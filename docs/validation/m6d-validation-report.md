# M6D Validation Report

**Directive:** 032 (implement) + 033 (integrity audit + lock)  
**Baseline:** `517cab2e94a4b7ebc2c1127a110c78b939afb7fa` (M6C)  
**Date:** 2026-11-20

## 1. Evidence-fixture independence

- `EV-ACQ-LOG` is authored in `case_syn_001_h_evidence()` with explicit note that it is **not** extracted from the hypothesis run under evaluation.
- Comparison observations for H1/H2 acquisition predictions are built via `obs_from_catalog("EV-ACQ-LOG", …)` — same catalog record for both.
- Hypothesis catalog mutation does not alter evidence digests or physics hashes (`exp029`).
- Withheld `EV-ACQ-LOG` stays out of `selected_for_evaluation` until `with_acquisition_log_selection()`.
- Order-swap of hypothesis IDs yields **identical** comparison digests (`audit_hypothesis_order_swap_identical_digests`).
- **Limitation:** fixture independence is a controlled synthetic-test property, not authenticated authorship.

## 2. H1/H2 comparison results

| Stage | P-H1-empty | P-H2-empty | P-H1-alloc | P-H2-no-alloc | Winner |
|---|---|---|---|---|---|
| Shared (EV-EMPTY-T70 only) | compatible | compatible | not_tested | not_tested | none |
| + EV-ACQ-LOG | compatible | compatible | compatible | **incompatible** (conditional) | none |

Incompatible ≠ globally falsified: report unresolved note states a single incompatible prediction is not a global declaration the hypothesis is false.

## 3. Acquisition-event scope validation

| Case | Result |
|---|---|
| Same resource, success flag, window T=0..70 | comparable |
| Different `resource_id` | `not_comparable` |
| Outside time window | `not_comparable` |
| Empty-cache as acquisition | `not_comparable` (does not imply) |
| Missing log | `not_tested` |
| Success vs attempt | distinct observables |

## 4. Prediction-lock and post hoc revision trace

1. Register/lock H1+H2 prediction sets (prospective).  
2. Evaluate shared empty → both empty predictions compatible.  
3. Reveal acquisition log; re-evaluate **same locked sets** → H2 no-alloc incompatible.  
4. Revise H2 prediction → new set id/digest, `revised_post_hoc`; original set digest unchanged.  
5. Re-run original comparison → identical digest.  
6. Revised prediction cannot claim `prospective_locked`.  
**Limitation:** internal lock ≠ proof of prior ignorance.

## 5. Evidence-dependency behavior

- `EV-EMPTY-QUOTE` quotes `EV-EMPTY-T70` → `Dependent`.  
- Missing inventory → `not_tested`.  
- Negative locker finding requires documented scope.  
- Conflicting witness retained; no winner.  
- Approximate timestamps not collapsed to exact points.

## 6. Clock/arbitration sensitivity

H1 allocation notes record ideal arrival, scheduled arrival, quantization delay, arbitration order, request/allocated quantities, and an explicit statement that agent-ID arbitration is artificial — not physical priority. Authoritative clock unchanged.

## 7. Manifest and tamper guarantees

| Layer | Guarantee |
|---|---|
| Internal digest consistency | Recomputed SHA-256 over canonical JSON |
| Retained manifest verify | Hypothesis catalog tamper fails `verify_manifest` |
| Authenticated origin | **Not claimed** — no external trust root |

Compatibility verdicts are recomputed; stored labels are not authoritative.

## 8. Test counts

| Suite | Result |
|---|---|
| `gates_m6d` | 39/39 pass (30 experiments + audits + bench) |
| `cargo test --workspace` | all green |
| `gates_m3b_http` (live-inference) | 9/9 |
| Release build | pass |

## 9. Performance (release)

Fixed design: **8 predictions**, **8 evidence records** per comparison.

| Hypothesis reps | Mean elapsed (ms) |
|---|---|
| 2 | ~0.24 |
| 5 | ~0.28 |
| 10 | ~0.57 |
| 50 | ~2.55 |

Complexity: O(predictions × evidence checks) per comparison; BTreeMap catalogs; no distributed infra.

## 10. Commit / tree

See git after Directive 033 commit. M6E not started.

## 11. Remaining M6E prerequisites

- Authenticated external timestamp / review root for true blinded preregistration
- Broader allowlisted sim bindings only via typed extractors
- Researcher filters for discriminating candidates (still no utility/credibility scores)
- Separate ADR required before any Bayesian hypothesis ranking
