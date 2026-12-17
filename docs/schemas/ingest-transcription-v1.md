# Transcription schema v1

Rust: `nullwake_sim::evidence::ingest::Transcription`  
Schema version: `1.0.0`

## Methods

`manual` \| `existing_archival_transcription` \| `ocr_assisted` \| `unknown`

OCR cannot be marked fully `reviewed` without visible-source comparison.

## Corrections

`correct_transcription` creates a new ID with `revises` pointing at the prior transcription. Originals are retained.