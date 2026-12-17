# Source locator schema v1

Rust: `nullwake_sim::evidence::ingest::SourceLocator`  
Schema version: `1.0.0`

## Required

`locator_id`, `artifact_id`, and at least one of: page, text span, image region, paragraph/line id, original-language passage, or `locator_status=pending_manual_inspection`.

## Page semantics

| Field | Meaning |
|---|---|
| `internal_index_0` | Zero-based internal page index |
| `displayed_page_1` | One-based viewer page number |
| `printed_page_label` | Label printed on the original document |

These are not assumed equal.

## Image regions

`coordinate_space`: `normalized_0_1` (bbox in [0,1]) or `pixel` (requires `reference_width_px` / `reference_height_px`). Out-of-bounds regions are rejected.

## Revisions

Optional `revises` / `revision_reason` retain prior locator identities when a crop or passage pointer is corrected.

## Geometry vs passage coverage

`validate_locator` / image-region bounds establish **geometry validity** only. Passage coverage (`fully_visible` | `partially_visible` | `absent` | `uncertain` | `unassessed` | `requires_human_inspection`) is a separate assessment (`evidence::ingest::passage_coverage`). Geometry valid + passage unassessed is not passage-verified support. Machine-assisted assessments must not set human source verification.