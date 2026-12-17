# M6A validation report

**Directive:** 026 implement / **027 epistemic integrity audit + lock**  
**Baseline HEAD (pre-commit):** `e000cf3e1428c8d7e7065ed50b2bc05c11ef41e9` (M5E)  
**Status:** Audited and locked (commit after this report)

## Audit findings (Directive 027)

| Area | Finding | Action |
|---|---|---|
| `establishment_rank` | Universal numeric hierarchy treated Measurement above witness reports and Derived above sources — inappropriate | **Removed.** Replaced with `requires_reviewed_transition` denylist + `validate_transition` requiring justification |
| Conflict freeform | `freeform_notes` string equality used as measurement conditions | **Stopped.** Structured `measurement_conditions` only; freeform ignored |
| Conflict time/location | Partial | Extended: mutually exclusive times → compatible; structured location mismatch → not_comparable / insufficient_context |
| Trust root | unset | Reports disclose integrity-only; no authenticated origin claim |
| Digest change | Intentional | See below |

### Intentional catalog digest change

| | Digest |
|---|---|
| Pre-audit (026) | `4a6010338f23a1a6f86a87f491582e5b79e4c0b1423922d285dd729aae4e8302` |
| Post-audit (027) | `3de6740ca020f757ca13510fd608d9bfd8309e67c05cf28daa4a55797c8054ce` |

Cause: added structured `measurement_conditions` on claims; freeform notes no longer drive comparison semantics (fixture content updated accordingly). Schema version remains `1.0.0` (additive optional field).

## Suites (post-audit)

| Suite | Result |
|---|---|
| Workspace tests | see final run (includes `gates_m6a` **28**) |
| Feature-gated HTTP | **9** expected |
| Release build | OK |
| Experiments 001–020 + audit regressions | Covered by `gates_m6a` |

## CASE-SYN-001 (post-audit)

| Field | Value |
|---|---|
| catalog_id | `CASE-SYN-001` |
| catalog_digest | `3de6740ca020f757ca13510fd608d9bfd8309e67c05cf28daa4a55797c8054ce` |
| sources / evidence / claims / edges | 11 / 14 / 9 / 18 |
| trust_root | unset (integrity-only) |

Confirmed: power conflict preserved; quote/summary dependencies; documentary gap ≠ negative search; correction retains `EV-MEAS-01-ORIG`; hypothesis remains hypothetical/unresolved.

## Provenance trace (CL-FAIL-WINDOW)

```
start claim CL-FAIL-WINDOW
DerivedFrom → EV-CALC-01
DerivedFrom → EV-MAINT-01   (via calculation inputs)
DerivedFrom → EV-MEAS-01
```

## Conflict example

Exclusive categorical contradiction on `station_power_overnight` / `overnight_14_15_mar_2099`:

- `CL-POWER-A` = `shutdown` (Witness A)
- `CL-POWER-B` = `powered` (Witness B)
- Outcome: `contradiction` — no winner selected

`CL-V-A` vs `CL-V-B`: overlapping uncertainty + matching structured conditions → `compatible` even when freeform notes differ.

## Invalid-input / tamper findings

| Case | Result |
|---|---|
| Dangling refs / derivation cycle | Rejected |
| Support↔dispute mutual edges | Allowed (non-derivation; no false cycle) |
| Tamper source title / claim value / edge / corrects target | Manifest verify fails |
| Authenticated trust root | Not configured — disclosed |

## Acceptance gates A–X

Pass (audit regressions added for epistemic denylist, freeform isolation, extended tamper).

## Performance (release, synthetic catalogs)

| n | validate_ms | digest_ms | conflict_ms |
|---|---|---|---|
| 10 | ~0.04 | ~0.07 | ~0.01 |
| 100 | ~0.22 | ~0.36 | ~0.11 |
| 1000 | ~2.4 | ~3.5 | ~7.3 |

## Known limitations

- No authenticated trust root for real-world evidence
- No evidence→parameter binding
- No temporal constraint solver / GIS / detection probabilities
- Structured `measurement_conditions` compared by exact string equality

## M6B

Do not begin without an explicit directive. Prerequisites: binding contract, observation-coverage model, real-source acquisition policy, optional trust-root process.
