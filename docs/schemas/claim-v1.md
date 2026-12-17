# Claim schema v1

Rust: `nullwake_sim::evidence::Claim`  
Schema version: `1.0.0`

## Status meanings (evidentiary record, not objective truth)

| Status | Meaning |
|---|---|
| `reported` | Asserted by ≥1 source; not yet assessed against others |
| `supported` | Supporting evidence refs recorded — not “proven true” |
| `disputed` | Supporting and disputing evidence both present |
| `unresolved` | Insufficient comparable evidence |
| `retracted` | Withdrawn by originator/curator |
| `superseded` | Replaced for forward use; original retained |

## Typed values

`text`, `categorical` (+ `exclusive`), `number` (+ units, optional absolute uncertainty), `boolean` (+ required `scope`), `temporal`, `spatial`, `unknown`.

Optional structured `measurement_conditions` (exact-string compare). `freeform_notes` must not drive conflict detection.

No numerical confidence scores. No automatic ranking by source category or epistemic class.
