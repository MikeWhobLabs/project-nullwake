# Compatibility result schema v1.0.0 (M6D)

| Result | Meaning |
|---|---|
| compatible | Evidence does not contradict the tested prediction under declared rules |
| incompatible | Evidence contradicts the prediction (conditional on model/assumptions) |
| partially_compatible | Mixed facets |
| not_tested | No available observation (missing ≠ negative) |
| insufficient_context | Observation lacks comparison-critical context |
| not_comparable | Scope/units/subject/observable mismatch |
| unsupported_model | Prediction unresolved or mapping unsupported |

Assessment fields: prediction_id, evidence_id?, result, explanation, checks[], dependencies[], conditional_incompatibility.
