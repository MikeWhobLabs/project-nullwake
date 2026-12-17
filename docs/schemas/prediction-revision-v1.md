# Prediction revision schema v1.0.0 (M6D)

Revisions never mutate a locked prediction set in place.

| Field | Notes |
|---|---|
| revises_set | Prior prediction_set_id |
| version | Monotonic increment |
| lock_kind | Always `revised_post_hoc` for post-evaluation edits |
| predictions | Contains **original** predictions plus new revised entries |
| prediction.revises | Original prediction_id |
| prediction.revision_reason | Required human reason |
| digest | New digest; original set digest unchanged |

Cannot upgrade a revised/retrospective prediction to `prospective_locked`.
