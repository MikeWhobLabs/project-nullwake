# CASE-002-VOYNICH — Voynich Manuscript Investigation

**Milestones:** M7A (Foundation) + M7B (Evidence & Transcription Provenance) + M7C (Hypotheses & Statistical Baselines) + M7D (Held-Out Validation & Reproducible Reporting)  
**Subject:** Beinecke MS 408 (Voynich Manuscript) writing system  
**Output Namespace:** `runs/CASE-002-VOYNICH/<experiment_id>/`

## Current Contents (M7D)

- `case_manifest.json`: Validated `CaseManifest` (`nullwake-research`) referencing the corpus catalog, hypothesis registry, section-level partition manifest, and locked M7C/M7D experiment definitions.
- `corpus_catalog.json` & `sources/raw/*.ivtff.txt`: Six-folio (`f1r`, `f1v`, `f2r`, `f2v`, `f75r`, `f76r`) software-validation fixture across four IVTFF 2.0 witness excerpts (`W-ZL3B`, `W-IT2A`, `W-VT0E`, `W-CD2A`).
- `hypotheses/hypothesis_registry.json`: Registered competing hypothesis families (`H1-MECHANICAL-GENERATION`, `H2-ENCODED-NATURAL-LANGUAGE`, `H3-HYBRID-MIXED-SYSTEM`) with `not_yet_specified` predictions and explicit falsifiers.
- `partitions/part_m7d_6f_section_v1.json`: Section-level partition manifest isolating `herbal` (`development`: `f1v`, `f2r`, `f2v`), `text_only` (`validation`: `f1r`, `f76r`), and `biological` (`held_out`: `f75r`) across all witnesses.
- `experiments/exp_m7c_baseline_v1.locked.json`: Locked (`PredictionsLocked`) M7C baseline experimental definition.
- `experiments/exp_m7d_heldout_v1.locked.json`: Locked (`PredictionsLocked`, `confirmatory_held_out`) M7D held-out validation experimental definition bound to `part-m7d-6f-section-v1`.

Mechanical-generation investigations (M8) remain deferred.

## Non-Negotiable Principle

**Nullwake evaluates explanations. It does not manufacture certainty.**

Reproducing observed statistical properties of Voynichese is not proof that a simulated or mechanical process produced the original manuscript. The six-folio fixture is not representative of the entire Voynich Manuscript.
