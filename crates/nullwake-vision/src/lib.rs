//! Deterministic forensic imaging and optical calibration foundation for Project Nullwake (M10A/M10B).
//!
//! Zero external image-codec dependencies: implements baseline uncompressed TIFF I/O
//! (with explicit `WhiteIsZero` / `BlackIsZero` polarity handling), stored-DEFLATE PNG
//! inspection output, immutable raster provenance, coarse-to-fine NCC registration,
//! quality-gated streaming HDR exposure-bracket fusion, synthetic optical calibration checks,
//! illumination flattening, occlusion masking, curved-paper baseline rectification,
//! multi-pass similarity alignment + feathered mosaic building, and line/column pitch extraction.

pub mod align;
pub mod catalog;
pub mod error;
pub mod fft2d;
pub mod flatten;
pub mod font;
pub mod hdr;
pub mod layout;
pub mod mask;
pub mod mlse;
pub mod png;
pub mod provenance;
pub mod raster;
pub mod rectify;
pub mod register;
pub mod score;
pub mod sweep;
pub mod synthetic;
pub mod tiff;
pub mod typeface;
pub mod whitened;

pub use align::{
    build_lr_mosaic, estimate_similarity_to_all, refine_right_to_left_overlap, AlignmentReport,
    MosaicReport, SimilaritySearchConfig, SimilarityTransform,
};
pub use catalog::{VisionArtifactRecord, VisionCatalog, VISION_CATALOG_SCHEMA_VERSION};
pub use error::{Result, VisionError};
pub use fft2d::{
    convolve2d_same, fft1d_inplace, fft2d_inplace, hann_2d_window, next_pow2, phase_scramble_2d,
    real_to_complex_padded, Complex64,
};
pub use flatten::{
    box_blur_3pass_f32, flatten_illumination, FlattenConfig, FlattenMode, FlattenStats,
};
pub use font::{
    render_phrase_gray, render_phrase_template, render_single_char_template, ForwardOpticsParams,
    GLYPH_H, GLYPH_W,
};
pub use hdr::{
    fuse_bracket_images, fuse_bracket_paths, FrameFusionDiagnostic, HdrFusionConfig,
    HdrFusionSummary,
};
pub use layout::{extract_memo_layout, render_layout_overlay_u8, DetectedLine, MemoLayoutReport};
pub use mask::{OcclusionMask, OcclusionMaskSpec, Point2D, Polygon, OCCLUSION_MASK_SCHEMA_VERSION};
pub use mlse::{
    decode_line_mode_a, decode_line_mode_a_from_ink, decode_line_mode_b_gated,
    merge_dual_scan_mode_a, run_m11b_mlse_pipeline, summarize_null_controls, DualScanModeAColumn,
    GatedModeBColumn, IsiChannelModel, LexiconTrie, LineIdentifiabilityCertificate, MlseDecodeSpec,
    MlseDualScanReport, MlseLineSpec, ModeAColumnPosterior, ModeBGatedResult,
    SingleScanModeADecode, ALPHABET_SIZE, MLSE_ALPHABET, MLSE_SPEC_SCHEMA_VERSION,
};
pub use png::{encode_png_u8, write_png_u8};
pub use provenance::{RasterLineage, RasterTransformStep, RASTER_LINEAGE_SCHEMA_VERSION};
pub use raster::{GrayImageU16, RasterStats, Rect};
pub use rectify::{
    estimate_fold_model, estimate_text_wave, FoldModel, RectificationConfig, RectificationModel,
    WaveControlPoint,
};
pub use register::{
    compute_ncc_shift, estimate_quadrant_shifts, estimate_translation, warp_translate_bilinear,
    QuadrantShift, RegistrationConfig, RegistrationResult,
};
pub use score::{
    calibrate_forward_optics, decode_blind_line_lattice, evaluate_dual_scan_experiment,
    score_hypothesis_slot, AnchorCalibrationSpec, BlindCellVote, BlindLineReadout,
    CalibratedOptics, CandidateScore, DualScanEvaluationReport, DualScanSlotVerdict,
    NullDistributionStats, SingleScanEvaluation, SlotCandidateSpec, SlotEvaluationResult,
    SlotHypothesisSpec, VisionHypothesisSpec, HYPOTHESIS_SPEC_SCHEMA_VERSION,
};
pub use sweep::{
    evaluate_dual_scan_word_sweeps, score_word_sweep_slot, CombinedWordRank, DualScanWordConsensus,
    DualScanWordSweepReport, SingleScanWordSweep, VisionWordSweepSpec, WordCandidateScore,
    WordSweepSlotResult, WordSweepSlotSpec, WORD_SWEEP_SPEC_SCHEMA_VERSION,
};
pub use synthetic::{
    gaussian_blur, render_teletype_lines, run_synthetic_calibration,
    run_synthetic_calibration_with_raster, SyntheticCalibrationConfig, SyntheticCalibrationReport,
};
pub use tiff::{
    inspect_tiff_header, read_tiff, write_tiff_u16, write_tiff_u8, TiffArtifact, TiffMetadata,
};
pub use typeface::{
    render_sharp_phrase_ink, render_sharp_phrase_ink_with_width, render_sharp_single_char_ink,
    render_sharp_single_char_ink_with_width, TypefaceFamily, TypefaceStyle,
};
pub use whitened::{
    compute_channel_capacity, compute_local_whitened_stats, estimate_noise_psd, image_to_ink_f64,
    render_gaussian_psf, render_physical_psf, run_dual_scan_optics_benchmark,
    solve_nonparametric_psf, ChannelCapacityReport, DualScanOpticsReport, NoisePsdModel,
    OpticsBenchmarkSpec, PhraseWhitenedCheck, PhysicalPsfParams, PsfComparisonRow, PsfKernel2D,
    SingleScanOpticsReport, TypefaceBenchmarkRow, WhitenedPatchContext, WhitenedScore,
    OPTICS_BENCHMARK_SCHEMA_VERSION,
};

pub const VISION_API_VERSION: &str = "1.5.0";
