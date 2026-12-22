//! CASE-002 Voynich Manuscript evidence, transcription provenance, and normalization (M7B).
//!
//! Intentionally isolated from `nullwake-sim` physical simulation code.
//! Distinguishes transcription alphabets (e.g., EVA, Currier), file formats
//! (e.g., IVTFF 2.0), and independent vs. derived transcription witnesses.

pub mod ablation;
pub mod baseline;
pub mod chord_wheel;
pub mod comparative;
pub mod compare;
pub mod corpus;
pub mod dose_response;
pub mod epistemic;
pub mod error;
pub mod eval_protocol;
pub mod folio;
pub mod generators;
pub mod held_out;
pub mod ivtff;
pub mod m8e_eval;
pub mod metrics;
pub mod naibbe_hybrid;
pub mod normalize;
pub mod source;
pub mod uncertainty;
pub mod witness;

pub use ablation::{
    analyze_state_space_and_periodicity, baseline_canonical_complexity,
    build_fixed_parameter_2x2_configs, build_refit_grid_on_dev, compute_matched_vocab_comparison,
    default_m8d_hypothesis_registry, default_m8d_locked_experiment, m8d_canonical_complexity,
    run_m8d_ablation_experiment, verify_m8d_ablation_bundle, AdvancementRule, BoundaryResetRule,
    CanonicalComplexityRecord, FactorialCell, FactorialCellMetricOutcome, FactorialEffectContrasts,
    M8dAblationReport, M8dWheelConfig, M8dWheelGenerator, MatchedVocabComparison,
    StageAReproductionRecord, StageBMechanismTests, StageDRefitCandidateRecord,
    StageHSensitivityRow, StateSpacePeriodicityRecord, ABLATION_REPORT_SCHEMA_VERSION,
    MATCHED_FIXED_VOCAB_WINDOW,
};
pub use baseline::{
    compute_witness_baseline, run_locked_baseline_experiment, CharNgramResult,
    CorpusScopeLimitations, GlyphFrequencyResult, GlyphPositionResult, PositionCounts,
    TokenFrequencyResult, TokenLengthResult, VoynichBaselineReport, WitnessBaselineMeasurement,
    BASELINE_REPORT_SCHEMA_VERSION,
};
pub use chord_wheel::{
    analyze_chord_wheel_state_space, default_m9a_hypothesis_registry,
    default_m9a_locked_experiment, enumerate_m9a_chord_wheel_suite, fit_coupled_chord_disks_on_dev,
    fit_tier3_circle_rings_on_dev, run_m9a_chord_wheel_experiment, verify_m9a_chord_wheel_bundle,
    ApertureCutout, ApertureWindowKind, ChordWheelGenerator, ChordWheelSpec,
    ChordWheelStateSpaceRecord, ChordWheelTier, CoupledDisks, M9aCandidateResult,
    M9aChordWheelReport, M9aQ13ReferenceRow, M9aSensitivityRow, MaskAdvanceRule,
    CHORD_WHEEL_REPORT_SCHEMA_VERSION, M9A_TIER2_SUFFIX_DISK_LEN, MAX_M9A_CANDIDATE_BUDGET,
    MIN_M9A_CYCLE_LEN_GATE, MIN_M9A_THEO_VOCAB_GATE, MIN_M9A_VAL_MATCHED_TTR_GATE_PPM,
};
pub use comparative::{
    compare_model_against_target, run_m8c_comparative_experiment, verify_m8c_comparative_bundle,
    ComparativeExperimentReport, H1SearchCandidateRecord, LatinControlMetadata, MetricSnapshot,
    ModelTargetComparison, StageASoftwareValidation, StageSensitivityRecord,
    COMPARATIVE_REPORT_SCHEMA_VERSION,
};
pub use compare::{compare_witness_baselines, FolioLineCountComparison, WitnessComparisonResult};
pub use corpus::{
    validate_corpus_on_disk, CorpusValidationReport, CoverageDifference, VoynichCorpusCatalog,
    CORPUS_CATALOG_SCHEMA_VERSION,
};
pub use dose_response::{
    analyze_dose_state_space, baseline_dose_complexity, build_m8d1_dose_response_suite,
    compute_dose_complexity, default_m8d1_hypothesis_registry, default_m8d1_locked_experiment,
    run_m8d1_dose_response_experiment, verify_m8d1_dose_response_bundle, DoseArm,
    DoseCandidateResult, DoseComplexityRecord, DoseConfig, DoseGenerator, DoseStateSpaceRecord,
    FrozenFinalistOutcome, GradedBoundaryRule, IntermittentLocalRule, M8d1DoseResponseReport,
    M8d1SensitivityRow, DOSE_RESPONSE_REPORT_SCHEMA_VERSION, MAX_M8D1_CANDIDATE_BUDGET,
    MIN_REACHABLE_STATES_GATE, MIN_VAL_MATCHED_TTR_GATE_PPM,
};
pub use epistemic::{
    MeasurementEvidentiaryStatus, MeasurementProvenanceHeader, MeasurementUnitLayer,
    UncertaintyExclusionCounts,
};
pub use error::{Result, VoynichError};
pub use eval_protocol::{
    verify_research_evaluation_bundle, DevValEvaluationResult, DevelopmentValidationView,
    EvaluationConfig, LockedHeldOutEvaluationRunner, ResearchEvaluationReport, RoleNormalizedSlice,
    EVALUATION_PROTOCOL_VERSION, RESEARCH_EVALUATION_REPORT_SCHEMA_VERSION,
};
pub use folio::{FolioId, FolioMetadata, GroupResolution, ManuscriptSection};
pub use generators::{
    build_generated_corpus_slice, fit_h1_wheel_candidates_on_dev, normalize_classical_latin,
    GeneratedCorpusSlice, H1WheelConfig, H1WheelGenerator, H2CipherTarget, H2VerboseCipherModel,
    H3DeferredSpec, LineResetMode, MechanicalAssessment, ModelComplexityProfile, N0IidSymbolModel,
    N1TokenShuffleModel, N2CharMarkovModel, GENERATORS_SCHEMA_VERSION,
};
pub use held_out::{
    run_held_out_experiment, validate_partition_against_corpus, verify_held_out_bundle,
    DirectPartitionObservation, HeldOutEvaluationOutcome, HeldOutEvaluationReport,
    IndependentVerificationReport, LockedHypothesisPredictionEntry,
    NormalizationDependentMeasurement, PartitionOverlapSummary, PartitionTotals,
    PartitionValidationSummary, HELD_OUT_REPORT_SCHEMA_VERSION,
};
pub use ivtff::{
    parse_ivtff_20, IvtffHeader, ParsedFolioHeader, ParsedIvtffDocument, RawWitnessLine,
};
pub use m8e_eval::{
    bind_m8e_confirmatory_spec, build_m8e_complexity_breakdown, check_m8e_corpus_eligibility,
    default_m8e_locked_experiment, run_m8e_independent_evaluation, verify_m8e_evaluation_bundle,
    write_m8e_evaluator_package, CorpusEligibilitySummary, EvidenceExposureInventory,
    FrozenModelDigestEntry, FrozenModelPackage, FrozenN1ModelStub, GroupScoreRow,
    M8eComplexityBreakdown, M8eEvaluationReport, M8eSensitivityRow, PairedBootstrapComparison,
    EXCLUDED_QUIRES, M8E_DEFAULT_BOOTSTRAP_REPLICATES, M8E_EXPOSURE_SCHEMA_VERSION, M8E_MIN_FOLIOS,
    M8E_MIN_QUIRES, M8E_PACKAGE_SCHEMA_VERSION, M8E_REPORT_SCHEMA_VERSION,
};
pub use metrics::{
    compare_research_metrics, compute_research_metrics, BootstrapMetricInterval,
    BootstrapUncertaintyReport, ConditionalEntropyMetrics, CorrelatedBootstrapSummary,
    CrossFolioVocabularyMetrics, GroupVariationEntry, LinePositionMetrics,
    PairwiseMetricSensitivity, RepetitionDistanceMetrics, SectionVariationMetrics,
    SymbolPositionShares, TokenPositionMetrics, WitnessResearchMetrics,
    RESEARCH_METRICS_SCHEMA_VERSION,
};
pub use naibbe_hybrid::{
    default_m9b_hypothesis_registry, default_m9b_locked_experiment, encrypt_naibbe_stochastic,
    encrypt_naibbe_wheel_scheduled, normalize_naibbe_latin, normalize_naibbe_latin_words,
    run_m9b_naibbe_hybrid_experiment, verify_m9b_naibbe_hybrid_bundle, CompactVolvelleCipherModel,
    M9bComplexityRecord, M9bContrastRow, M9bModelResult, M9bNaibbeHybridReport, M9bSensitivityRow,
    NaibbeBigramCatalog, NaibbeCipherConfig, NaibbeEncryptionStats, NaibbeTableMetadata,
    NaibbeTableOrigin, NaibbeTableSet, WheelNaibbeConfig, DEFAULT_NAIBBE_MAX_RETRIES,
    EXPECTED_GRESHKO_CSV_SHA256, NAIBBE_ALPHABET, NAIBBE_HYBRID_REPORT_SCHEMA_VERSION,
    NAIBBE_RESPACE_WHEEL_19, NAIBBE_STATES, NAIBBE_TABLES, NAIBBE_WHEEL_13,
};
pub use normalize::{
    currier_conservative_v1, eva_conservative_v1, eva_split_uncertain_space_v1,
    normalize_witness_bytes, NormalizationProfile, NormalizationTransform, NormalizedLine,
    NormalizedWitnessDocument, NORMALIZATION_PROFILE_SCHEMA_VERSION, NORMALIZED_DOC_SCHEMA_VERSION,
};
pub use source::{LicenseStatus, SourceArtifact, SourceKind, SOURCE_ARTIFACT_SCHEMA_VERSION};
pub use uncertainty::{UncertaintyMarkerKind, UncertaintySpan};
pub use witness::{
    assess_witness_pair_independence, PairwiseIndependence, TranscriptionAlphabet,
    TranscriptionFileFormat, TranscriptionLineage, TranscriptionWitness,
    WitnessIndependenceAssessment, WitnessIndependenceKind, WITNESS_SCHEMA_VERSION,
};
