//! Project Nullwake CLI.
//!
//! Commands:
//!   nullwake validate --config <path>
//!   nullwake run --config <path> [--seed <u64>] [--output <dir>]
//!   nullwake replay --config <path> [--seed <u64>] [--output <dir>]
//!   nullwake compare --left <result.json> --right <result.json>
//!   nullwake benchmark --config <path> [--warmup <n>] [--iterations <n>]
//!   nullwake evidence <subcommand> --catalog <path>
//!   nullwake ingest <subcommand>
//!   nullwake case <list|inspect|validate>
//!   nullwake voynich <list-sources|inspect-witness|validate-corpus|normalize|provenance>

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use clap::{Parser, Subcommand};
use nullwake_sim::compare::CompareReport;
use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::evidence::catalog::{verify_catalog_manifest, EvidenceCatalogManifest};
use nullwake_sim::evidence::provenance::EntityRef;
use nullwake_sim::evidence::unknown::PresenceKind;
use nullwake_sim::evidence::validation::validate_or_err;
use nullwake_sim::evidence::EvidenceCatalog;
use nullwake_sim::output::RunBundle;
use nullwake_sim::NullwakeError;

#[derive(Debug, Parser)]
#[command(
    name = "nullwake",
    version,
    about = "Headless forensic simulation laboratory (Project Nullwake)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Validate an experiment configuration file without running.
    Validate {
        #[arg(long, value_name = "PATH")]
        config: PathBuf,
    },
    /// Run a simulation from a configuration file.
    Run {
        #[arg(long, value_name = "PATH")]
        config: PathBuf,
        /// Override the configuration seed.
        #[arg(long)]
        seed: Option<u64>,
        /// Directory for run outputs (default: ./runs/<experiment_id>).
        #[arg(long, value_name = "DIR")]
        output: Option<PathBuf>,
    },
    /// Replay a previous configuration (same semantics as run; re-executes physics).
    Replay {
        #[arg(long, value_name = "PATH")]
        config: PathBuf,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long, value_name = "DIR")]
        output: Option<PathBuf>,
    },
    /// Compare two run result bundles for semantic identity.
    Compare {
        #[arg(long, value_name = "PATH")]
        left: PathBuf,
        #[arg(long, value_name = "PATH")]
        right: PathBuf,
    },
    /// Measure wall-clock runtime of an environment simulation (baseline only).
    Benchmark {
        #[arg(long, value_name = "PATH")]
        config: PathBuf,
        #[arg(long, default_value_t = 1)]
        warmup: u32,
        #[arg(long, default_value_t = 5)]
        iterations: u32,
    },
    /// Evidence catalog operations (M6A; isolated from simulation physics).
    Evidence {
        #[command(subcommand)]
        command: EvidenceCommands,
    },
    /// Uncertainty catalog operations (M6B; isolated from evidence content and physics).
    Uncertainty {
        #[command(subcommand)]
        command: UncertaintyCommands,
    },
    /// Ensemble / reviewed binding operations (M6C).
    Ensemble {
        #[command(subcommand)]
        command: EnsembleCommands,
    },
    /// Hypothesis / prediction comparison operations (M6D).
    Hypothesis {
        #[command(subcommand)]
        command: HypothesisCommands,
    },
    /// Historical source ingestion operations (M6E).
    Ingest {
        #[command(subcommand)]
        command: IngestCommands,
    },
    /// Multi-case registry, metadata inspection, and manifest validation (M7A).
    Case {
        #[command(subcommand)]
        command: CaseCommands,
    },
    /// CASE-002 Voynich Manuscript evidence and transcription provenance (M7B).
    Voynich {
        #[command(subcommand)]
        command: VoynichCommands,
    },
    /// Deterministic forensic imaging, TIFF provenance, and optical calibration (M10A).
    Vision {
        #[command(subcommand)]
        command: VisionCommands,
    },
}

#[derive(Debug, Subcommand)]
enum VisionCommands {
    /// Inspect a baseline uncompressed grayscale TIFF header and pixel statistics.
    InspectTiff {
        #[arg(long, value_name = "PATH")]
        file: PathBuf,
    },
    /// Validate a vision_catalog.json file and optionally verify on-disk raw file SHA-256 digests.
    ValidateCatalog {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        /// Case root directory containing relative artifact paths (default: parent of catalog).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Verify every cataloged file exists locally and matches byte size and SHA-256.
        #[arg(long, default_value_t = false)]
        verify_bytes: bool,
    },
    /// Run deterministic M10A synthetic optical calibration and anti-hallucination checks.
    CalibrateSynthetic {
        #[arg(long, default_value_t = 42)]
        seed: u64,
        /// Optional output directory for calibration_report.json and preview PNG.
        #[arg(long, value_name = "DIR")]
        output: Option<PathBuf>,
    },
    /// Stream, register, tone-align, and HDR-fuse a brightness-bracket series from a vision catalog.
    FuseSeries {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        /// Series identifier (e.g., All, L, R).
        #[arg(long)]
        series: String,
        /// Directory for fused TIFF, preview PNG, and provenance JSON report.
        #[arg(long, value_name = "DIR")]
        output: PathBuf,
        /// Reference brightness step within the series (e.g., 70 or 75).
        #[arg(long, default_value_t = 70)]
        reference_step: u32,
        /// Maximum integer translation search radius in pixels.
        #[arg(long, default_value_t = 24)]
        max_shift: u32,
        /// Optional registration/tone ROI formatted as x,y,width,height.
        #[arg(long)]
        roi: Option<String>,
        /// Optional case root directory (default: parent of catalog).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Exclude non-reference frames whose post-registration NCC falls below this threshold.
        #[arg(long)]
        min_ncc: Option<f64>,
        /// Exclude non-reference frames whose post-alignment residual MAD exceeds this threshold.
        #[arg(long)]
        max_mad: Option<f64>,
        /// Compute 4-quadrant local shift diagnostics on non-reference frames.
        #[arg(long, default_value_t = false)]
        diagnose_quadrants: bool,
    },
    /// Similarity-align fused L and R 2x passes onto All and render a feathered mosaic (M10B).
    AlignPasses {
        #[arg(long, value_name = "PATH")]
        all: PathBuf,
        #[arg(long, value_name = "PATH")]
        left: PathBuf,
        #[arg(long, value_name = "PATH")]
        right: PathBuf,
        #[arg(long, value_name = "DIR")]
        output: PathBuf,
    },
    /// Flatten illumination, apply optional mask, rectify paper wave, and extract line layout (M10B).
    RectifyMemo {
        #[arg(long, value_name = "PATH")]
        input: PathBuf,
        #[arg(long, value_name = "DIR")]
        output: PathBuf,
        /// Optional ROI formatted as x,y,width,height.
        #[arg(long)]
        roi: Option<String>,
        /// 3-pass separable box-blur radius for local illumination flattening.
        #[arg(long, default_value_t = 75)]
        flatten_radius: u32,
        /// Number of overlapping horizontal strips for text-wave tracking.
        #[arg(long, default_value_t = 16)]
        strips: u32,
        /// Maximum vertical wave tracking shift in pixels.
        #[arg(long, default_value_t = 80)]
        max_strip_dy: i32,
        /// Minimum vertical spacing between detected text lines in pixels.
        #[arg(long, default_value_t = 120)]
        min_line_pitch: u32,
        /// Minimum candidate character-pitch lag in pixels.
        #[arg(long, default_value_t = 35)]
        char_pitch_min: u32,
        /// Maximum candidate character-pitch lag in pixels.
        #[arg(long, default_value_t = 160)]
        char_pitch_max: u32,
        /// Optional JSON occlusion mask specification path.
        #[arg(long, value_name = "PATH")]
        mask_json: Option<PathBuf>,
    },
    /// Score a locked competing-hypothesis spec against rectified All (and optional LR) scans (M10C/M10D).
    ScoreHypotheses {
        /// Path to a digest-locked VisionHypothesisSpec JSON file.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// Path to rectified_All flat-fielded 16-bit TIFF.
        #[arg(long, value_name = "PATH")]
        all: PathBuf,
        /// Optional path to rectified_LR mosaic flat-fielded 16-bit TIFF.
        #[arg(long, value_name = "PATH")]
        lr: Option<PathBuf>,
        /// Scale ratio of LR mosaic pixels per All pixel (from M10B align-passes).
        #[arg(long, default_value_t = 1.9295)]
        lr_scale: f64,
        /// Output directory for JSON scores, Markdown summary, and optional line strips.
        #[arg(long, value_name = "DIR")]
        output: PathBuf,
        /// Emit cropped line-strip PNGs and run zero-prior blind character lattice decoding.
        #[arg(long, default_value_t = false)]
        emit_line_strips: bool,
    },
    /// Run fixed-position single-word dictionary sweeps with gap-matched empirical nulls (M10D).
    WordSweep {
        /// Path to a digest-locked VisionWordSweepSpec JSON file.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// Path to rectified_All flat-fielded 16-bit TIFF.
        #[arg(long, value_name = "PATH")]
        all: PathBuf,
        /// Optional path to rectified_LR mosaic flat-fielded 16-bit TIFF.
        #[arg(long, value_name = "PATH")]
        lr: Option<PathBuf>,
        /// Scale ratio of LR mosaic pixels per All pixel (from M10B align-passes).
        #[arg(long, default_value_t = 1.9295)]
        lr_scale: f64,
        /// Output directory for JSON scores and Markdown summary.
        #[arg(long, value_name = "DIR")]
        output: PathBuf,
    },
    /// Run empirical noise PSD, 2D PSF inversion, 1947 typeface ID, and channel-capacity diagnostics (M11A).
    CalibrateOptics {
        /// Path to a digest-locked OpticsBenchmarkSpec JSON file.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// Path to rectified_All flat-fielded 16-bit TIFF.
        #[arg(long, value_name = "PATH")]
        all: PathBuf,
        /// Optional path to rectified_LR mosaic flat-fielded 16-bit TIFF.
        #[arg(long, value_name = "PATH")]
        lr: Option<PathBuf>,
        /// Scale ratio of LR mosaic pixels per All pixel (from M10B align-passes).
        #[arg(long, default_value_t = 1.9295)]
        lr_scale: f64,
        /// Output directory for JSON report, Markdown summary, and diagnostic PNGs.
        #[arg(long, value_name = "DIR")]
        output: PathBuf,
    },
    /// Run M11B prereq confound closure + ISI-aware whitened MLSE decoder (Mode A, gated Mode B, nulls).
    DecodeMlse {
        /// Path to a digest-locked MlseDecodeSpec JSON file.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// Path to rectified_All flat-fielded 16-bit TIFF.
        #[arg(long, value_name = "PATH")]
        all: PathBuf,
        /// Optional path to rectified_LR mosaic flat-fielded 16-bit TIFF.
        #[arg(long, value_name = "PATH")]
        lr: Option<PathBuf>,
        /// Scale ratio of LR mosaic pixels per All pixel (from M10B align-passes).
        #[arg(long, default_value_t = 1.9295)]
        lr_scale: f64,
        /// Case root directory containing lexicon_relative_path.
        #[arg(long, value_name = "DIR")]
        case_dir: PathBuf,
        /// Output directory for JSON report, Markdown certificate, and diagnostic PNGs.
        #[arg(long, value_name = "DIR")]
        output: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum VoynichCommands {
    /// List evidence sources registered in the CASE-002 corpus catalog.
    ListSources {
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// Inspect a registered transcription witness and its lineage/format metadata.
    InspectWitness {
        /// Witness identifier (e.g., W-ZL3B, W-IT2A, W-VT0E, W-CD2A).
        #[arg(long)]
        witness: String,
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// Validate corpus integrity, raw file SHA-256 digests, IVTFF structure, and normalization.
    ValidateCorpus {
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// Deterministically normalize a witness under a versioned normalization profile.
    Normalize {
        /// Witness identifier to normalize.
        #[arg(long)]
        witness: String,
        /// Normalization profile ID (e.g., norm-eva-conservative-v1).
        #[arg(long)]
        profile: String,
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Output JSON path (default: ./runs/CASE-002-VOYNICH/normalized/<witness>_<profile>.json).
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
    },
    /// Display source provenance metadata, witness lineage, and pairwise independence.
    Provenance {
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// List registered competing hypotheses for CASE-002 (M7C).
    ListHypotheses {
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// Inspect a registered hypothesis definition as JSON (M7C).
    InspectHypothesis {
        /// Hypothesis identifier (e.g., H1-MECHANICAL-GENERATION).
        #[arg(long)]
        hypothesis: String,
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// Validate an experiment definition JSON file and verify its lock digest if present (M7C).
    ValidateExperiment {
        /// Path to an experiment definition JSON file.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
    },
    /// Register and lock a Draft or Registered experiment definition without overwriting (M7C).
    LockExperiment {
        /// Path to a Draft or Registered experiment definition JSON file.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// Destination path for the locked experiment definition JSON (must not already exist).
        #[arg(long, value_name = "PATH")]
        output: PathBuf,
        /// Non-empty reason for locking the experimental definition.
        #[arg(long)]
        reason: String,
        /// Optional investigator/actor label.
        #[arg(long)]
        actor: Option<String>,
    },
    /// Run deterministic M7C baseline measurements from a locked experiment definition.
    RunBaseline {
        /// Path to a PredictionsLocked experiment definition JSON file.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Output report path (default: ./runs/CASE-002-VOYNICH/baselines/<experiment_id>_report.json).
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
    },
    /// Inspect and verify a baseline report JSON file (M7C).
    InspectReport {
        /// Path to a VoynichBaselineReport JSON file.
        #[arg(long, value_name = "PATH")]
        report: PathBuf,
    },
    /// Create and validate a disjoint dataset partition manifest (M7D).
    CreatePartition {
        /// Partition identifier (e.g., part-m7d-6f-section-v1).
        #[arg(long)]
        partition_id: String,
        /// Grouping rule: section_level or folio_level.
        #[arg(long, default_value = "section_level")]
        grouping: String,
        /// Comma-separated folio identifiers for the development partition.
        #[arg(long)]
        dev: String,
        /// Optional comma-separated folio identifiers for the validation partition.
        #[arg(long)]
        val: Option<String>,
        /// Comma-separated folio identifiers for the held-out evaluation partition.
        #[arg(long)]
        held_out: String,
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Destination path for the partition manifest JSON.
        #[arg(long, value_name = "PATH")]
        output: PathBuf,
        /// Optional descriptive note recorded in the partition manifest.
        #[arg(long)]
        note: Option<String>,
        /// Optional explicit corpus catalog JSON path (defaults to <case-dir>/corpus_catalog.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Comma-separated grouping constraints to enforce (folio,bifolium,quire,section,scribal_hand,currier_language).
        #[arg(long)]
        enforce: Option<String>,
        /// Allow folios with unknown/disputed group metadata when enforcing constraints.
        #[arg(long, default_value_t = false)]
        allow_unknown: bool,
    },
    /// Validate a partition manifest against the corpus catalog and check disjointness (M7D).
    ValidatePartition {
        /// Path to a PartitionManifest JSON file.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Optional explicit corpus catalog JSON path (defaults to <case-dir>/corpus_catalog.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
    },
    /// Execute a locked held-out experiment and write report + reproducibility manifest (M7D).
    RunHeldOut {
        /// Path to a PredictionsLocked held-out experiment definition JSON file.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// Path to the locked PartitionManifest JSON file.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Output HeldOutEvaluationReport JSON path.
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
        /// Output ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest_output: Option<PathBuf>,
        /// Optional override for volatile executed_at_utc metadata.
        #[arg(long)]
        timestamp_utc: Option<String>,
    },
    /// Independently re-execute and verify a held-out report and reproducibility manifest (M7D).
    VerifyReport {
        /// Path to the locked experiment definition JSON file.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// Path to the locked PartitionManifest JSON file.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Path to the stored HeldOutEvaluationReport JSON file.
        #[arg(long, value_name = "PATH")]
        report: PathBuf,
        /// Path to the stored ExperimentReproducibilityManifest JSON file.
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// Inspect and verify an ExperimentReproducibilityManifest JSON file (M7D).
    InspectManifest {
        /// Path to an ExperimentReproducibilityManifest JSON file.
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
    },
    /// Evaluate M8B research metrics and correlated block-bootstrap intervals on a partitioned corpus.
    EvaluateCorpus {
        /// Optional corpus catalog JSON path (defaults to <case-dir>/corpus_catalog.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Path to the validated PartitionManifest JSON file.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Path to locked experiment JSON (required unless --dev-val-only is set).
        #[arg(long, value_name = "PATH")]
        spec: Option<PathBuf>,
        /// CASE-002 directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Seed for deterministic folio/quire block bootstrap (default: 0).
        #[arg(long, default_value_t = 0)]
        bootstrap_seed: u64,
        /// Number of block bootstrap replicates (default: 200).
        #[arg(long, default_value_t = 200)]
        bootstrap_replicates: usize,
        /// Output report path.
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
        /// Output reproducibility manifest path (when running locked spec).
        #[arg(long, value_name = "PATH")]
        manifest_output: Option<PathBuf>,
        /// Optional override for volatile executed_at_utc metadata.
        #[arg(long)]
        timestamp_utc: Option<String>,
        /// Restrict access to Development and Validation partitions only (never load HeldOut).
        #[arg(long, default_value_t = false)]
        dev_val_only: bool,
    },
    /// Execute locked M8C 6-stage comparative generative experiment (`H1`, `N0..N2`, `H2`).
    RunComparative {
        /// Corpus catalog JSON path (defaults to <case-dir>/research_corpus/corpus_catalog_m8b_v1.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Locked M8C comparative experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// CASE-002 root directory for hypothesis registry (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Output ComparativeExperimentReport JSON path.
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
        /// Output ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest_output: Option<PathBuf>,
        /// Optional override for volatile executed_at_utc metadata.
        #[arg(long)]
        timestamp_utc: Option<String>,
    },
    /// Independently re-execute and verify a stored M8C comparative report & manifest.
    VerifyComparative {
        /// Corpus catalog JSON path (defaults to <case-dir>/research_corpus/corpus_catalog_m8b_v1.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Locked M8C comparative experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// Stored ComparativeExperimentReport JSON path.
        #[arg(long, value_name = "PATH")]
        report: PathBuf,
        /// Stored ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
        /// CASE-002 root directory for hypothesis registry (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// Execute locked M8D 2x2 mechanical ablation & periodicity experiment.
    RunM8dAblation {
        /// Corpus catalog JSON path (defaults to <case-dir>/research_corpus/corpus_catalog_m8b_v1.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Locked M8D experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// M8D HypothesisRegistry JSON path (defaults to <case-dir>/hypotheses/hypothesis_registry_m8d_v2.json).
        #[arg(long, value_name = "PATH")]
        hypotheses: Option<PathBuf>,
        /// CASE-002 root directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Output M8dAblationReport JSON path.
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
        /// Output ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest_output: Option<PathBuf>,
        /// Optional override for volatile executed_at_utc metadata.
        #[arg(long)]
        timestamp_utc: Option<String>,
    },
    /// Independently re-execute and verify a stored M8D ablation report & manifest.
    VerifyM8dAblation {
        /// Corpus catalog JSON path (defaults to <case-dir>/research_corpus/corpus_catalog_m8b_v1.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Locked M8D experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// M8D HypothesisRegistry JSON path (defaults to <case-dir>/hypotheses/hypothesis_registry_m8d_v2.json).
        #[arg(long, value_name = "PATH")]
        hypotheses: Option<PathBuf>,
        /// Stored M8dAblationReport JSON path.
        #[arg(long, value_name = "PATH")]
        report: PathBuf,
        /// Stored ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
        /// CASE-002 root directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// Execute locked M8D.1 bounded 18-candidate mechanical dose-response experiment.
    RunM8d1DoseResponse {
        /// Corpus catalog JSON path (defaults to <case-dir>/research_corpus/corpus_catalog_m8b_v1.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Locked M8D.1 experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// M8D.1 HypothesisRegistry JSON path (defaults to <case-dir>/hypotheses/hypothesis_registry_m8d1_v3.json).
        #[arg(long, value_name = "PATH")]
        hypotheses: Option<PathBuf>,
        /// CASE-002 root directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Output M8d1DoseResponseReport JSON path.
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
        /// Output ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest_output: Option<PathBuf>,
        /// Optional override for volatile executed_at_utc metadata.
        #[arg(long)]
        timestamp_utc: Option<String>,
    },
    /// Independently re-execute and verify a stored M8D.1 dose-response report & manifest.
    VerifyM8d1DoseResponse {
        /// Corpus catalog JSON path (defaults to <case-dir>/research_corpus/corpus_catalog_m8b_v1.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Locked M8D.1 experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// M8D.1 HypothesisRegistry JSON path (defaults to <case-dir>/hypotheses/hypothesis_registry_m8d1_v3.json).
        #[arg(long, value_name = "PATH")]
        hypotheses: Option<PathBuf>,
        /// Stored M8d1DoseResponseReport JSON path.
        #[arg(long, value_name = "PATH")]
        report: PathBuf,
        /// Stored ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
        /// CASE-002 root directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// Validate external corpus eligibility against M8E exposure exclusions and sample thresholds.
    CheckM8eCorpus {
        /// Corpus catalog JSON path.
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Corpus root directory containing raw files (defaults to catalog parent dir).
        #[arg(long, value_name = "DIR")]
        corpus_root: Option<PathBuf>,
        /// Frozen M8E EvidenceExposureInventory JSON path.
        #[arg(long, value_name = "PATH")]
        exposure_inventory: PathBuf,
        /// Primary independent transcription witness ID in the corpus catalog.
        #[arg(long)]
        primary_witness: String,
        /// Permit execution on synthetic non-historical infrastructure fixtures (< 60 folios).
        #[arg(long, default_value_t = false)]
        allow_synthetic_fixture: bool,
    },
    /// Bind the locked M8E-A pre-corpus protocol to an external catalog and partition without altering frozen settings.
    BindM8eSpec {
        /// Frozen pre-corpus protocol LockedExperimentDefinition JSON path.
        #[arg(long, value_name = "PATH")]
        protocol_spec: PathBuf,
        /// Administered external corpus catalog JSON path.
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        /// Administered locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Primary independent transcription witness ID in the administered corpus.
        #[arg(long)]
        primary_witness: String,
        /// Bound experiment identifier (must differ from the protocol ID).
        #[arg(long)]
        experiment_id: String,
        /// UTC timestamp for registration/lock history.
        #[arg(long)]
        timestamp_utc: Option<String>,
        /// Output path for bound LockedExperimentDefinition JSON.
        #[arg(long, value_name = "PATH")]
        output: PathBuf,
    },
    /// Execute M8E frozen-model evaluation on an eligible held-out corpus or synthetic validation fixture.
    RunM8eEval {
        /// FrozenModelPackage JSON path.
        #[arg(long, value_name = "PATH")]
        package: PathBuf,
        /// Frozen EvidenceExposureInventory JSON path.
        #[arg(long, value_name = "PATH")]
        exposure_inventory: PathBuf,
        /// Locked (and bound for M8E-B) M8E experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// Corpus catalog JSON path.
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Corpus root directory containing raw files (defaults to catalog parent dir).
        #[arg(long, value_name = "DIR")]
        corpus_root: Option<PathBuf>,
        /// Primary independent transcription witness ID in the corpus catalog.
        #[arg(long)]
        primary_witness: String,
        /// Permit execution on synthetic non-historical infrastructure fixtures (< 60 folios).
        #[arg(long, default_value_t = false)]
        allow_synthetic_fixture: bool,
        /// Output M8eEvaluationReport JSON path.
        #[arg(long, value_name = "PATH")]
        report_out: PathBuf,
        /// Output ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest_out: PathBuf,
        /// Optional override for volatile executed_at_utc metadata.
        #[arg(long)]
        timestamp_utc: Option<String>,
    },
    /// Independently re-execute and verify a stored M8E evaluation report & reproducibility manifest.
    VerifyM8eEval {
        /// FrozenModelPackage JSON path.
        #[arg(long, value_name = "PATH")]
        package: PathBuf,
        /// Frozen EvidenceExposureInventory JSON path.
        #[arg(long, value_name = "PATH")]
        exposure_inventory: PathBuf,
        /// Locked M8E experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// Corpus catalog JSON path.
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Corpus root directory containing raw files (defaults to catalog parent dir).
        #[arg(long, value_name = "DIR")]
        corpus_root: Option<PathBuf>,
        /// Primary independent transcription witness ID in the corpus catalog.
        #[arg(long)]
        primary_witness: String,
        /// Permit verification on synthetic non-historical infrastructure fixtures (< 60 folios).
        #[arg(long, default_value_t = false)]
        allow_synthetic_fixture: bool,
        /// Stored M8eEvaluationReport JSON path.
        #[arg(long, value_name = "PATH")]
        report: PathBuf,
        /// Stored ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
    },
    /// Deterministically reconstruct frozen_model_package.json from M8B Development corpus + verified Pliny control.
    BuildM8ePackage {
        /// M8B research corpus directory containing corpus_catalog_m8b_v1.json and controls/pliny_nh20_latin_excerpt.txt.
        #[arg(
            long,
            value_name = "DIR",
            default_value = "cases/CASE-002-VOYNICH/research_corpus"
        )]
        research_dir: PathBuf,
        /// Output path for frozen_model_package.json.
        #[arg(long, value_name = "PATH")]
        output: PathBuf,
        /// Optional expected canonical package_digest SHA-256 to verify before writing (e.g., M8E-A frozen digest).
        #[arg(long, value_name = "SHA256")]
        expected_package_digest: Option<String>,
        /// Allow overwriting an existing output file.
        #[arg(long, default_value_t = false)]
        overwrite: bool,
    },
    /// Execute locked M9B faithful Naibbe cipher & deterministic-wheel H3 hybrid experiment.
    RunM9bNaibbeHybrid {
        /// Corpus catalog JSON path (defaults to <case-dir>/research_corpus/corpus_catalog_m8b_v1.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Locked M9B experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// M9B HypothesisRegistry JSON path (defaults to <case-dir>/hypotheses/hypothesis_registry_m9b_v4.json).
        #[arg(long, value_name = "PATH")]
        hypotheses: Option<PathBuf>,
        /// CASE-002 root directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Output M9bNaibbeHybridReport JSON path.
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
        /// Output ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest_output: Option<PathBuf>,
        /// Optional override for volatile executed_at_utc metadata.
        #[arg(long)]
        timestamp_utc: Option<String>,
    },
    /// Independently re-execute and verify a stored M9B Naibbe & H3 hybrid report & manifest.
    VerifyM9bNaibbeHybrid {
        /// Corpus catalog JSON path (defaults to <case-dir>/research_corpus/corpus_catalog_m8b_v1.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Locked M9B experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// M9B HypothesisRegistry JSON path (defaults to <case-dir>/hypotheses/hypothesis_registry_m9b_v4.json).
        #[arg(long, value_name = "PATH")]
        hypotheses: Option<PathBuf>,
        /// Stored M9bNaibbeHybridReport JSON path.
        #[arg(long, value_name = "PATH")]
        report: PathBuf,
        /// Stored ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
        /// CASE-002 root directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
    /// Execute locked M9A bounded 36-device 3-tier Chord-Wheel grammar & enumeration experiment.
    RunM9aChordWheel {
        /// Corpus catalog JSON path (defaults to <case-dir>/research_corpus/corpus_catalog_m8b_v1.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Locked M9A experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// M9A HypothesisRegistry JSON path (defaults to <case-dir>/hypotheses/hypothesis_registry_m9a_v5.json).
        #[arg(long, value_name = "PATH")]
        hypotheses: Option<PathBuf>,
        /// CASE-002 root directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
        /// Output M9aChordWheelReport JSON path.
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
        /// Output ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest_output: Option<PathBuf>,
        /// Optional override for volatile executed_at_utc metadata.
        #[arg(long)]
        timestamp_utc: Option<String>,
    },
    /// Independently re-execute and verify a stored M9A Chord-Wheel report & manifest.
    VerifyM9aChordWheel {
        /// Corpus catalog JSON path (defaults to <case-dir>/research_corpus/corpus_catalog_m8b_v1.json).
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
        /// Locked PartitionManifest JSON path.
        #[arg(long, value_name = "PATH")]
        partition: PathBuf,
        /// Locked M9A experiment definition JSON path.
        #[arg(long, value_name = "PATH")]
        spec: PathBuf,
        /// M9A HypothesisRegistry JSON path (defaults to <case-dir>/hypotheses/hypothesis_registry_m9a_v5.json).
        #[arg(long, value_name = "PATH")]
        hypotheses: Option<PathBuf>,
        /// Stored M9aChordWheelReport JSON path.
        #[arg(long, value_name = "PATH")]
        report: PathBuf,
        /// Stored ExperimentReproducibilityManifest JSON path.
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
        /// CASE-002 root directory (default: ./cases/CASE-002-VOYNICH).
        #[arg(long, value_name = "DIR")]
        case_dir: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
enum CaseCommands {
    /// List registered investigation cases.
    List {
        /// Directory containing case folders (default: ./cases).
        #[arg(long, value_name = "DIR")]
        cases_dir: Option<PathBuf>,
    },
    /// Inspect a registered case manifest or a manifest file as JSON.
    Inspect {
        /// Case identifier to inspect (e.g., CASE-002-VOYNICH).
        #[arg(long)]
        case: Option<String>,
        /// Explicit path to a case_manifest.json file.
        #[arg(long, value_name = "PATH")]
        manifest: Option<PathBuf>,
        /// Directory containing case folders (default: ./cases).
        #[arg(long, value_name = "DIR")]
        cases_dir: Option<PathBuf>,
    },
    /// Validate a case_manifest.json file and verify its embedded digest if set.
    Validate {
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum IngestCommands {
    /// Validate synthetic ingest fixture and write catalog JSON.
    ValidateFixtures {
        #[arg(long, value_name = "DIR")]
        store: PathBuf,
        #[arg(long, value_name = "DIR")]
        output: Option<PathBuf>,
    },
    /// Import local bytes as an immutable artifact + acquisition record.
    ImportArtifact {
        #[arg(long, value_name = "DIR")]
        store: PathBuf,
        #[arg(long, value_name = "PATH")]
        file: PathBuf,
        #[arg(long)]
        acquisition_id: String,
        #[arg(long)]
        catalog: PathBuf,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        content_type: Option<String>,
    },
    /// Verify artifact digest against on-disk bytes.
    VerifyArtifact {
        #[arg(long, value_name = "DIR")]
        store: PathBuf,
        #[arg(long)]
        artifact_id: String,
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
    /// Inspect acquisition metadata.
    InspectAcquisition {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        #[arg(long)]
        id: String,
    },
    /// Trace ingest provenance edges from an entity.
    TraceLineage {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        /// Entity kind: artifact | acquisition | transcription | translation | candidate_claim
        #[arg(long)]
        kind: String,
        #[arg(long)]
        id: String,
    },
    /// Inspect a source locator.
    InspectLocator {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        #[arg(long)]
        id: String,
    },
    /// List candidate claims pending human review.
    ReviewQueue {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        /// Restrict to active historical claims (excludes superseded history + synthetic fixtures).
        #[arg(long, default_value_t = false)]
        historical_active: bool,
    },
    /// Record an explicitly authorized human review decision (does not fabricate identity).
    RecordReview {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        #[arg(long)]
        subject_kind: String,
        #[arg(long)]
        subject_id: String,
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        actor: String,
        #[arg(long, default_value_t = false)]
        human: bool,
        #[arg(long)]
        event_id: String,
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
    },
    /// Validate an ingest catalog.
    Validate {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
    /// Rebuild digest offline (no network).
    Rebuild {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
    /// Verify ingest catalog against retained manifest.
    VerifyManifest {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
    },
    /// Export human-readable ingest report.
    ExportReport {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum HypothesisCommands {
    /// Validate synthetic hypothesis + evidence fixtures.
    ValidateFixtures,
    /// Inspect hypothesis catalog (fixture or JSON path).
    Inspect {
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
    },
    /// Lock info for a prediction set in the synthetic fixture.
    InspectPredictions {
        #[arg(long, default_value = "PS-H1-v1")]
        set: String,
    },
    /// Run shared-empty then discriminating acquisition comparison.
    CompareDemo {
        #[arg(long, value_name = "DIR")]
        output: Option<PathBuf>,
    },
    /// List discriminating observables for H1 vs H2.
    Discriminating,
    /// Print assumption ledgers.
    Assumptions,
    /// Verify catalog digest against recomputed digest.
    Verify {
        #[arg(long, value_name = "PATH")]
        catalog: Option<PathBuf>,
    },
    /// Write fixture catalogs to disk.
    WriteFixture {
        #[arg(long, value_name = "DIR")]
        output: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum EnsembleCommands {
    /// List allowlisted parameter targets.
    ListTargets,
    /// Validate synthetic ensemble fixtures (bindings + uncertainty + base config).
    ValidateFixtures,
    /// Run a small deterministic speed sweep on the M4D factor-B base config.
    RunDemoSweep {
        #[arg(long, default_value_t = 3)]
        levels: usize,
        #[arg(long, value_name = "DIR")]
        output: Option<PathBuf>,
    },
    /// Print RNG algorithm version and sampling contract note.
    SamplingInfo,
}

#[derive(Debug, Subcommand)]
enum UncertaintyCommands {
    /// Validate an uncertainty catalog JSON bundle.
    Validate {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
    /// List models.
    ListModels {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
    /// Print digest / optional report.
    Digest {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        #[arg(long, default_value_t = false)]
        report: bool,
    },
    /// Verify against trusted manifest.
    Verify {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
    },
    /// Write CASE-SYN-001-U synthetic uncertainty fixture.
    WriteFixture {
        #[arg(long, value_name = "PATH")]
        output: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum EvidenceCommands {
    /// Validate an evidence catalog JSON bundle.
    Validate {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
    /// List sources (deterministic id order).
    ListSources {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
    /// List evidence records.
    ListEvidence {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
    /// Inspect a claim by id.
    InspectClaim {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        #[arg(long)]
        claim: String,
    },
    /// Trace derivation provenance from an entity.
    TraceProvenance {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        /// Entity kind: source | evidence | claim
        #[arg(long)]
        kind: String,
        #[arg(long)]
        id: String,
    },
    /// Find claims by subject and/or type.
    FindClaims {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        #[arg(long)]
        subject: Option<String>,
        #[arg(long = "type")]
        claim_type: Option<String>,
    },
    /// Report structured conflicts.
    Conflicts {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
    /// Report unresolved / unknown field presence.
    Unknowns {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
    },
    /// Verify catalog digest against a trusted manifest JSON.
    Verify {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        #[arg(long, value_name = "PATH")]
        manifest: PathBuf,
    },
    /// Print catalog digest and optional full evidence report.
    Digest {
        #[arg(long, value_name = "PATH")]
        catalog: PathBuf,
        #[arg(long, default_value_t = false)]
        report: bool,
    },
    /// Write the built-in CASE-SYN-001 synthetic fixture to a path.
    WriteFixture {
        #[arg(long, value_name = "PATH")]
        output: PathBuf,
    },
}

fn main() -> ExitCode {
    let builder = std::thread::Builder::new()
        .name("nullwake-main".into())
        .stack_size(16 * 1024 * 1024);
    let handle = match builder.spawn(run) {
        Ok(h) => h,
        Err(err) => {
            eprintln!("error: failed to spawn runtime thread: {err}");
            return ExitCode::FAILURE;
        }
    };
    match handle.join() {
        Ok(Ok(code)) => code,
        Ok(Err(err)) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
        Err(_) => {
            eprintln!("error: nullwake worker thread panicked");
            ExitCode::FAILURE
        }
    }
}

fn run() -> std::result::Result<ExitCode, NullwakeError> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Validate { config } => {
            let cfg = ExperimentConfig::load_toml(&config)?;
            println!(
                "OK  experiment_id={} schema={} seed={}",
                cfg.experiment_id, cfg.schema_version, cfg.simulation.seed
            );
            Ok(ExitCode::SUCCESS)
        }
        Commands::Run {
            config,
            seed,
            output,
        }
        | Commands::Replay {
            config,
            seed,
            output,
        } => {
            let code = execute_run(&config, seed, output)?;
            Ok(code)
        }
        Commands::Compare { left, right } => {
            let a = RunBundle::read_json(&left)?;
            let b = RunBundle::read_json(&right)?;
            let report = CompareReport::compare_bundles(&a, &b);
            println!("{}", serde_json::to_string_pretty(&report)?);
            if report.identical {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::from(2))
            }
        }
        Commands::Benchmark {
            config,
            warmup,
            iterations,
        } => {
            if iterations == 0 {
                return Err(NullwakeError::Validation(
                    "benchmark iterations must be > 0".into(),
                ));
            }
            let cfg = ExperimentConfig::load_toml(&config)?;
            for _ in 0..warmup {
                let _ = SimulationEngine::run(&cfg)?;
            }
            let mut times_ms = Vec::with_capacity(iterations as usize);
            for _ in 0..iterations {
                let start = Instant::now();
                let _ = SimulationEngine::run(&cfg)?;
                times_ms.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            let mean = times_ms.iter().sum::<f64>() / times_ms.len() as f64;
            let min = times_ms.iter().cloned().fold(f64::INFINITY, f64::min);
            let max = times_ms.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            println!("benchmark");
            println!("  config: {}", config.display());
            println!("  experiment_id: {}", cfg.experiment_id);
            println!("  duration_seconds: {}", cfg.simulation.duration_seconds);
            println!("  time_step_seconds: {}", cfg.simulation.time_step_seconds);
            println!("  warmup: {warmup}");
            println!("  iterations: {iterations}");
            println!("  mean_ms: {mean:.3}");
            println!("  min_ms: {min:.3}");
            println!("  max_ms: {max:.3}");
            println!("  build: {}", env!("CARGO_PKG_VERSION"));
            println!("  note: baseline measurement only; no performance target asserted");
            Ok(ExitCode::SUCCESS)
        }
        Commands::Evidence { command } => run_evidence(command),
        Commands::Uncertainty { command } => run_uncertainty(command),
        Commands::Ensemble { command } => run_ensemble(command),
        Commands::Hypothesis { command } => run_hypothesis(command),
        Commands::Ingest { command } => run_ingest(command),
        Commands::Case { command } => run_case(command),
        Commands::Voynich { command } => run_voynich(command),
        Commands::Vision { command } => run_vision(command),
    }
}

fn parse_roi_arg(raw: &str) -> std::result::Result<nullwake_vision::Rect, NullwakeError> {
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() != 4 {
        return Err(NullwakeError::Config(format!(
            "invalid --roi '{raw}': expected x,y,width,height"
        )));
    }
    let parse_u32 = |s: &str| {
        s.trim()
            .parse::<u32>()
            .map_err(|e| NullwakeError::Config(format!("invalid --roi value '{s}': {e}")))
    };
    Ok(nullwake_vision::Rect {
        x: parse_u32(parts[0])?,
        y: parse_u32(parts[1])?,
        width: parse_u32(parts[2])?,
        height: parse_u32(parts[3])?,
    })
}

fn run_vision(command: VisionCommands) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_vision::{
        fuse_bracket_paths, read_tiff, run_synthetic_calibration_with_raster, write_png_u8,
        write_tiff_u16, HdrFusionConfig, RasterLineage, RasterTransformStep, RegistrationConfig,
        SyntheticCalibrationConfig, VisionCatalog,
    };
    let map_v = |e: nullwake_vision::VisionError| NullwakeError::Config(e.to_string());

    match command {
        VisionCommands::InspectTiff { file } => {
            let artifact = read_tiff(&file).map_err(map_v)?;
            let stats = artifact.image.stats();
            let payload = serde_json::json!({
                "metadata": artifact.metadata,
                "canonical_pixel_sha256": artifact.image.canonical_pixel_sha256(),
                "stats": stats,
            });
            println!("{}", serde_json::to_string_pretty(&payload)?);
            Ok(ExitCode::SUCCESS)
        }
        VisionCommands::ValidateCatalog {
            catalog,
            case_dir,
            verify_bytes,
        } => {
            let cat = VisionCatalog::load_json(&catalog).map_err(map_v)?;
            let embedded_ok = cat.catalog_digest.is_some();
            if embedded_ok {
                cat.verify_embedded_digest().map_err(map_v)?;
            }
            let verified_count = if verify_bytes {
                let root = case_dir
                    .or_else(|| catalog.parent().map(Path::to_path_buf))
                    .unwrap_or_else(|| PathBuf::from("."));
                cat.verify_local_files(&root).map_err(map_v)?
            } else {
                0
            };
            println!(
                "OK  case_id={} artifacts={} embedded_digest={} verified_bytes={}",
                cat.case_id,
                cat.artifacts.len(),
                embedded_ok,
                verified_count
            );
            Ok(ExitCode::SUCCESS)
        }
        VisionCommands::CalibrateSynthetic { seed, output } => {
            let cfg = SyntheticCalibrationConfig {
                seed,
                ..SyntheticCalibrationConfig::default()
            };
            let (report, fused) = run_synthetic_calibration_with_raster(&cfg).map_err(map_v)?;
            if let Some(dir) = output {
                fs::create_dir_all(&dir)?;
                fs::write(
                    dir.join("calibration_report.json"),
                    serde_json::to_vec_pretty(&report)?,
                )?;
                let preview_bytes = fused.to_u8_percentile_stretch(1.0, 99.0);
                write_png_u8(
                    &dir.join("synthetic_fused_preview.png"),
                    fused.width,
                    fused.height,
                    &preview_bytes,
                )
                .map_err(map_v)?;
            }
            println!("{}", serde_json::to_string_pretty(&report)?);
            if report.all_checks_passed {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::FAILURE)
            }
        }
        VisionCommands::FuseSeries {
            catalog,
            series,
            output,
            reference_step,
            max_shift,
            roi,
            case_dir,
            min_ncc,
            max_mad,
            diagnose_quadrants,
        } => {
            let cat = VisionCatalog::load_json(&catalog).map_err(map_v)?;
            let root = case_dir
                .or_else(|| catalog.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from("."));
            let mut frames: Vec<(u32, PathBuf)> = cat
                .artifacts
                .iter()
                .filter(|a| a.series == series)
                .map(|a| (a.brightness_step, root.join(&a.relative_path)))
                .collect();
            frames.sort_by_key(|(step, _)| *step);
            if frames.is_empty() {
                return Err(NullwakeError::Config(format!(
                    "no artifacts found for series '{series}' in {}",
                    catalog.display()
                )));
            }
            let parsed_roi = match roi {
                Some(r) => Some(parse_roi_arg(&r)?),
                None => None,
            };
            let cfg = HdrFusionConfig {
                reference_step,
                registration: RegistrationConfig {
                    max_shift_px: max_shift,
                    roi: parsed_roi,
                    ..RegistrationConfig::default()
                },
                min_ncc_after: min_ncc,
                max_residual_mad: max_mad,
                diagnose_quadrants,
                ..HdrFusionConfig::default()
            };

            let (fused, summary) = fuse_bracket_paths(&series, &frames, &cfg).map_err(map_v)?;
            fs::create_dir_all(&output)?;
            let tif_path = output.join(format!("fused_{series}_u16.tif"));
            let png_path = output.join(format!("fused_{series}_preview.png"));
            let rep_path = output.join(format!("fused_{series}_report.json"));

            write_tiff_u16(&tif_path, &fused).map_err(map_v)?;
            let preview_img = fused.resize_max_width_bilinear(1600).map_err(map_v)?;
            let preview_u8 = preview_img.to_u8_percentile_stretch(1.0, 99.0);
            write_png_u8(
                &png_path,
                preview_img.width,
                preview_img.height,
                &preview_u8,
            )
            .map_err(map_v)?;

            let src_shas: Vec<String> = summary
                .frames
                .iter()
                .map(|f| f.raw_file_sha256.clone())
                .collect();
            let lineage = RasterLineage::new(
                &cat.case_id,
                format!("fused-{series}-ref{reference_step}"),
                &summary.fused_pixel_sha256,
                src_shas.clone(),
                vec![RasterTransformStep {
                    step_id: format!("hdr-fuse-{series}"),
                    operation: "coarse_to_fine_ncc_register_and_hat_weight_hdr_fuse".into(),
                    parameters_json: serde_json::to_value(&cfg)?,
                    input_digests: src_shas,
                    output_digest: summary.fused_pixel_sha256.clone(),
                    notes: Some(
                        "Source TIFFs normalized to canonical BlackIsZero before registration."
                            .into(),
                    ),
                }],
            )
            .map_err(map_v)?;

            let report = serde_json::json!({
                "schema": "nullwake.vision_fusion_report.v1",
                "case_id": cat.case_id,
                "config": cfg,
                "summary": summary,
                "lineage": lineage,
            });
            fs::write(&rep_path, serde_json::to_vec_pretty(&report)?)?;

            println!(
                "OK  series={} frames={} included={} dims={}x{} coverage={:.2}% pixel_sha256={}",
                summary.series,
                summary.frame_count,
                summary.included_frame_count,
                summary.width,
                summary.height,
                summary.coverage_pct,
                summary.fused_pixel_sha256
            );
            Ok(ExitCode::SUCCESS)
        }
        VisionCommands::AlignPasses {
            all,
            left,
            right,
            output,
        } => {
            use nullwake_vision::{
                build_lr_mosaic, estimate_similarity_to_all, refine_right_to_left_overlap,
                SimilaritySearchConfig,
            };
            let all_art = read_tiff(&all).map_err(map_v)?;
            let left_art = read_tiff(&left).map_err(map_v)?;
            let right_art = read_tiff(&right).map_err(map_v)?;
            let cfg = SimilaritySearchConfig::default();

            let left_align =
                estimate_similarity_to_all(&all_art.image, &left_art.image, &cfg).map_err(map_v)?;
            let right_align = estimate_similarity_to_all(&all_art.image, &right_art.image, &cfg)
                .map_err(map_v)?;
            let (right_tf_locked, lr_ncc_before, lr_ncc_after) = refine_right_to_left_overlap(
                &left_art.image,
                &left_align.transform,
                &right_art.image,
                &right_align.transform,
            )
            .map_err(map_v)?;
            let target_scale = 0.5 * (left_align.transform.scale + right_tf_locked.scale);

            let (mosaic, mosaic_rep) = build_lr_mosaic(
                (all_art.image.width, all_art.image.height),
                &left_art.image,
                &left_align.transform,
                &right_art.image,
                &right_tf_locked,
                target_scale,
            )
            .map_err(map_v)?;

            fs::create_dir_all(&output)?;
            let tif_path = output.join("mosaic_LR_u16.tif");
            let png_path = output.join("mosaic_LR_preview.png");
            let rep_path = output.join("align_passes_report.json");
            write_tiff_u16(&tif_path, &mosaic).map_err(map_v)?;
            let preview_img = mosaic.resize_max_width_bilinear(1600).map_err(map_v)?;
            write_png_u8(
                &png_path,
                preview_img.width,
                preview_img.height,
                &preview_img.to_u8_percentile_stretch(1.0, 99.0),
            )
            .map_err(map_v)?;

            let payload = serde_json::json!({
                "schema": "nullwake.vision_align_passes.v1",
                "config": cfg,
                "all_file_sha256": all_art.metadata.raw_file_sha256,
                "left_file_sha256": left_art.metadata.raw_file_sha256,
                "right_file_sha256": right_art.metadata.raw_file_sha256,
                "left_alignment": left_align,
                "right_alignment": right_align,
                "right_transform_lr_locked": right_tf_locked,
                "lr_overlap_ncc_before": lr_ncc_before,
                "lr_overlap_ncc_after": lr_ncc_after,
                "mosaic": mosaic_rep,
            });
            fs::write(&rep_path, serde_json::to_vec_pretty(&payload)?)?;

            println!(
                "OK  mosaic={}x{} scale={:.4}x L_ncc={:.4} R_ncc={:.4} LR_ncc={:.4}->{:.4} pixel_sha256={}",
                mosaic_rep.width,
                mosaic_rep.height,
                mosaic_rep.target_scale_vs_all,
                left_align.refined_ncc,
                right_align.refined_ncc,
                lr_ncc_before,
                lr_ncc_after,
                mosaic_rep.pixel_sha256
            );
            Ok(ExitCode::SUCCESS)
        }
        VisionCommands::RectifyMemo {
            input,
            output,
            roi,
            flatten_radius,
            strips,
            max_strip_dy,
            min_line_pitch,
            char_pitch_min,
            char_pitch_max,
            mask_json,
        } => {
            use nullwake_vision::{
                estimate_text_wave, extract_memo_layout, flatten_illumination,
                render_layout_overlay_u8, FlattenConfig, FlattenMode, OcclusionMask,
                OcclusionMaskSpec, Rect, RectificationConfig,
            };
            let art = read_tiff(&input).map_err(map_v)?;
            let w = art.image.width;
            let h = art.image.height;
            let roi_rect = match roi {
                Some(r) => parse_roi_arg(&r)?,
                None => Rect {
                    x: 0,
                    y: 0,
                    width: w,
                    height: h,
                },
            };
            roi_rect.validate_within(w, h).map_err(map_v)?;

            let full_mask = match mask_json {
                Some(mp) => {
                    let spec = OcclusionMaskSpec::load_json(&mp).map_err(map_v)?;
                    OcclusionMask::from_spec(&art.image, &spec).map_err(map_v)?
                }
                None => OcclusionMask::all_valid(w, h).map_err(map_v)?,
            };

            let flat_cfg = FlattenConfig {
                radius_px: flatten_radius,
                mode: FlattenMode::Ratio,
                output_gain: 1.0,
            };
            let roi_raw = art.image.crop(roi_rect).map_err(map_v)?;
            let roi_mask = full_mask.crop(roi_rect).map_err(map_v)?;
            let (roi_flat, flat_stats) =
                flatten_illumination(&roi_raw, &flat_cfg).map_err(map_v)?;

            let rect_cfg = RectificationConfig {
                roi: Rect {
                    x: 0,
                    y: 0,
                    width: roi_flat.width,
                    height: roi_flat.height,
                },
                num_strips: strips,
                max_strip_dy_px: max_strip_dy,
                vertical_margin_px: 0,
            };
            let wave_model =
                estimate_text_wave(&roi_flat, Some(&roi_mask), &rect_cfg).map_err(map_v)?;
            let rectified_flat = wave_model.rectify_image(&roi_flat).map_err(map_v)?;
            let rectified_mask = wave_model.rectify_mask(&roi_mask).map_err(map_v)?;
            let layout = extract_memo_layout(
                &rectified_flat,
                Some(&rectified_mask),
                min_line_pitch,
                (char_pitch_min, char_pitch_max),
            )
            .map_err(map_v)?;

            fs::create_dir_all(&output)?;
            let tif_path = output.join("rectified_flat_u16.tif");
            let prev_path = output.join("rectified_flat_preview.png");
            let ovl_path = output.join("rectified_layout_overlay.png");
            let rep_path = output.join("rectification_and_layout_report.json");

            write_tiff_u16(&tif_path, &rectified_flat).map_err(map_v)?;
            let prev_img = rectified_flat
                .resize_max_width_bilinear(1600)
                .map_err(map_v)?;
            write_png_u8(
                &prev_path,
                prev_img.width,
                prev_img.height,
                &prev_img.to_u8_percentile_stretch(1.0, 99.0),
            )
            .map_err(map_v)?;

            let overlay_u8 =
                render_layout_overlay_u8(&rectified_flat, Some(&rectified_mask), &layout);
            let overlay_img = nullwake_vision::GrayImageU16::from_u8(
                rectified_flat.width,
                rectified_flat.height,
                &overlay_u8,
            )
            .map_err(map_v)?
            .resize_max_width_bilinear(1600)
            .map_err(map_v)?;
            write_png_u8(
                &ovl_path,
                overlay_img.width,
                overlay_img.height,
                &overlay_img.to_u8_linear(),
            )
            .map_err(map_v)?;

            let report = serde_json::json!({
                "schema": "nullwake.vision_rectification_and_layout.v1",
                "input_file_sha256": art.metadata.raw_file_sha256,
                "source_roi": roi_rect,
                "flatten_stats": flat_stats,
                "source_mask_sha256": roi_mask.canonical_mask_sha256(),
                "rectified_mask_sha256": rectified_mask.canonical_mask_sha256(),
                "rectified_pixel_sha256": rectified_flat.canonical_pixel_sha256(),
                "wave_model": wave_model,
                "layout": layout,
            });
            fs::write(&rep_path, serde_json::to_vec_pretty(&report)?)?;

            println!(
                "OK  rectified={}x{} lines={} line_pitch={:?} char_pitch={:?} valid={:.1}% pixel_sha256={}",
                rectified_flat.width,
                rectified_flat.height,
                layout.detected_lines.len(),
                layout.median_line_pitch_px,
                layout.median_char_pitch_px,
                layout.valid_mask_fraction * 100.0,
                rectified_flat.canonical_pixel_sha256()
            );
            Ok(ExitCode::SUCCESS)
        }
        VisionCommands::ScoreHypotheses {
            spec,
            all,
            lr,
            lr_scale,
            output,
            emit_line_strips,
        } => {
            use nullwake_vision::{
                decode_blind_line_lattice, evaluate_dual_scan_experiment, VisionHypothesisSpec,
            };
            let hyp_spec = VisionHypothesisSpec::load_json(&spec).map_err(map_v)?;
            let all_art = read_tiff(&all).map_err(map_v)?;
            let lr_art = match &lr {
                Some(p) => Some(read_tiff(p).map_err(map_v)?),
                None => None,
            };

            let report = evaluate_dual_scan_experiment(
                &hyp_spec,
                &all_art.image,
                lr_art.as_ref().map(|a| &a.image),
                lr_scale,
            )
            .map_err(map_v)?;

            fs::create_dir_all(&output)?;
            let json_path = output.join("m10c_hypothesis_scores.json");
            fs::write(&json_path, serde_json::to_vec_pretty(&report)?)?;

            // Build concise human-readable Markdown summary table.
            let mut md = String::new();
            md.push_str(&format!(
                "# M10C Hypothesis Evaluation — `{}`\n\n",
                report.experiment_id
            ));
            md.push_str(&format!("- **Spec digest:** `{}`\n", report.spec_digest));
            let acal = &report.all_scan.calibrated_optics;
            md.push_str(&format!(
                "- **All anchor calibration (`{}`):** `NCC={:.4}`, `pitch={:.2} px`, `height={:.2} px`, `psf=({:.2}, {:.2}) px`, `ds={}x`\n",
                acal.anchor_text,
                acal.anchor_ncc,
                acal.params_full_res.char_pitch_px,
                acal.params_full_res.char_height_px,
                acal.params_full_res.psf_sigma_x,
                acal.params_full_res.psf_sigma_y,
                acal.work_downsample
            ));
            if let Some(rcal) = &report.all_scan.right_calibrated_optics {
                md.push_str(&format!(
                    "- **All right-wing anchor calibration (`{}`):** `NCC={:.4}`, `pitch={:.2} px`, `height={:.2} px`, `psf=({:.2}, {:.2}) px`, `ds={}x`\n",
                    rcal.anchor_text,
                    rcal.anchor_ncc,
                    rcal.params_full_res.char_pitch_px,
                    rcal.params_full_res.char_height_px,
                    rcal.params_full_res.psf_sigma_x,
                    rcal.params_full_res.psf_sigma_y,
                    rcal.work_downsample
                ));
            }
            if let Some(lrs) = &report.lr_scan {
                let lcal = &lrs.calibrated_optics;
                md.push_str(&format!(
                    "- **LR anchor calibration (`{}`):** `NCC={:.4}`, `pitch={:.2} px`, `height={:.2} px`, `psf=({:.2}, {:.2}) px`, `ds={}x`\n",
                    lcal.anchor_text,
                    lcal.anchor_ncc,
                    lcal.params_full_res.char_pitch_px,
                    lcal.params_full_res.char_height_px,
                    lcal.params_full_res.psf_sigma_x,
                    lcal.params_full_res.psf_sigma_y,
                    lcal.work_downsample
                ));
                if let Some(lrcal) = &lrs.right_calibrated_optics {
                    md.push_str(&format!(
                        "- **LR right-wing anchor calibration (`{}`):** `NCC={:.4}`, `pitch={:.2} px`, `height={:.2} px`, `psf=({:.2}, {:.2}) px`, `ds={}x`\n",
                        lrcal.anchor_text,
                        lrcal.anchor_ncc,
                        lrcal.params_full_res.char_pitch_px,
                        lrcal.params_full_res.char_height_px,
                        lrcal.params_full_res.psf_sigma_x,
                        lrcal.params_full_res.psf_sigma_y,
                        lrcal.work_downsample
                    ));
                }
            }
            md.push_str("\n## Dual-Scan Consensus\n\n");
            md.push_str("| Slot | Line | Verdict | All Winner | All z (NCC) | LR Winner | LR z (NCC) | Δx (px) |\n");
            md.push_str("|---|---|---|---|---|---|---|---|\n");
            for c in &report.consensus {
                let lrw = c.lr_winner.as_deref().unwrap_or("-");
                let lrz = match (c.lr_z, c.lr_ncc) {
                    (Some(z), Some(n)) => format!("{z:+.2} ({n:.4})"),
                    _ => "-".into(),
                };
                let dx = c
                    .x_align_diff_px_all
                    .map(|v| format!("{v:.1}"))
                    .unwrap_or_else(|| "-".into());
                md.push_str(&format!(
                    "| `{}` | {} | **{}** | `{}` | {:+.2} ({:.4}) | `{}` | {} | {} |\n",
                    c.slot_id,
                    c.line_label,
                    c.dual_verdict,
                    c.all_winner,
                    c.all_z,
                    c.all_ncc,
                    lrw,
                    lrz,
                    dx
                ));
            }
            md.push_str("\n## Detailed Candidate Rankings (All Scan)\n\n");
            for sl in &report.all_scan.slots {
                md.push_str(&format!(
                    "### `{}` ({}) — **{}** (`Δz={:.2}`, `ΔNCC={:.4}`)\n\n",
                    sl.slot_id, sl.line_label, sl.verdict, sl.delta_z_top2, sl.delta_ncc_top2
                ));
                md.push_str("| Rank | Hypothesis | Text | NCC | Null μ ± σ (p95) | z-score |\n");
                md.push_str("|---:|---|---|---:|---|---:|\n");
                for (i, r) in sl.ranked_candidates.iter().enumerate() {
                    md.push_str(&format!(
                        "| {} | `{}` | `{}` | {:.4} | {:.4} ± {:.4} ({:.4}) | {:+.2} |\n",
                        i + 1,
                        r.hypothesis_id,
                        r.text,
                        r.best_ncc,
                        r.null_stats.mean_ncc,
                        r.null_stats.std_ncc,
                        r.null_stats.p95_ncc,
                        r.z_score
                    ));
                }
                md.push('\n');
            }
            let md_path = output.join("m10c_summary.md");
            fs::write(&md_path, md)?;

            if emit_line_strips {
                let strips_dir = output.join("line_strips");
                fs::create_dir_all(&strips_dir)?;
                let mut blind_readouts = Vec::new();
                for slot in &hyp_spec.slots {
                    let b = slot.search_box_all;
                    if b.x + b.width <= all_art.image.width
                        && b.y + b.height <= all_art.image.height
                    {
                        let crop = all_art.image.crop(b).map_err(map_v)?;
                        let disp = crop.resize_max_width_bilinear(1600).map_err(map_v)?;
                        let png_path = strips_dir.join(format!("{}_All.png", slot.slot_id));
                        write_png_u8(
                            &png_path,
                            disp.width,
                            disp.height,
                            &disp.to_u8_percentile_stretch(1.0, 99.0),
                        )
                        .map_err(map_v)?;
                        let ro = decode_blind_line_lattice(
                            &all_art.image,
                            &slot.slot_id,
                            b,
                            &report.all_scan.calibrated_optics.params_full_res,
                        )
                        .map_err(map_v)?;
                        blind_readouts.push(ro);
                    }
                }
                fs::write(
                    output.join("blind_lattice_readout.json"),
                    serde_json::to_vec_pretty(&blind_readouts)?,
                )?;
            }

            let n_sup = report
                .consensus
                .iter()
                .filter(|c| {
                    c.dual_verdict == "CROSS_SCAN_SUPPORTED" || c.dual_verdict == "SUPPORTED"
                })
                .count();
            let n_con = report
                .consensus
                .iter()
                .filter(|c| c.dual_verdict == "CONTESTED_ABOVE_NOISE")
                .count();
            let n_und = report
                .consensus
                .iter()
                .filter(|c| c.dual_verdict == "UNDERDETERMINED")
                .count();
            println!(
                "OK  slots={} supported={} contested={} underdetermined={} all_anchor_ncc={:.4} lr_anchor_ncc={}",
                report.consensus.len(),
                n_sup,
                n_con,
                n_und,
                report.all_scan.calibrated_optics.anchor_ncc,
                report
                    .lr_scan
                    .as_ref()
                    .map(|l| format!("{:.4}", l.calibrated_optics.anchor_ncc))
                    .unwrap_or_else(|| "n/a".into())
            );
            Ok(ExitCode::SUCCESS)
        }
        VisionCommands::WordSweep {
            spec,
            all,
            lr,
            lr_scale,
            output,
        } => {
            use nullwake_vision::{evaluate_dual_scan_word_sweeps, VisionWordSweepSpec};
            let sweep_spec = VisionWordSweepSpec::load_json(&spec).map_err(map_v)?;
            let all_art = read_tiff(&all).map_err(map_v)?;
            let lr_art = match &lr {
                Some(p) => Some(read_tiff(p).map_err(map_v)?),
                None => None,
            };

            let report = evaluate_dual_scan_word_sweeps(
                &sweep_spec,
                &all_art.image,
                lr_art.as_ref().map(|a| &a.image),
                lr_scale,
            )
            .map_err(map_v)?;

            fs::create_dir_all(&output)?;
            let json_path = output.join("m10d_word_sweeps.json");
            fs::write(&json_path, serde_json::to_vec_pretty(&report)?)?;

            let mut md = String::new();
            md.push_str(&format!(
                "# M10D Fixed-Position Word Sweeps — `{}`\n\n",
                report.experiment_id
            ));
            md.push_str(&format!("- **Spec digest:** `{}`\n", report.spec_digest));
            let acal = &report.all_scan.calibrated_optics;
            md.push_str(&format!(
                "- **All left-wing anchor (`{}`):** `NCC={:.4}`, `pitch={:.2} px`, `height={:.2} px`, `psf=({:.2}, {:.2}) px`, `ds={}x`\n",
                acal.anchor_text,
                acal.anchor_ncc,
                acal.params_full_res.char_pitch_px,
                acal.params_full_res.char_height_px,
                acal.params_full_res.psf_sigma_x,
                acal.params_full_res.psf_sigma_y,
                acal.work_downsample
            ));
            if let Some(rcal) = &report.all_scan.right_calibrated_optics {
                md.push_str(&format!(
                    "- **All right-wing anchor (`{}`):** `NCC={:.4}`, `pitch={:.2} px`, `height={:.2} px`, `psf=({:.2}, {:.2}) px`, `ds={}x`\n",
                    rcal.anchor_text,
                    rcal.anchor_ncc,
                    rcal.params_full_res.char_pitch_px,
                    rcal.params_full_res.char_height_px,
                    rcal.params_full_res.psf_sigma_x,
                    rcal.params_full_res.psf_sigma_y,
                    rcal.work_downsample
                ));
            }
            if let Some(lrs) = &report.lr_scan {
                let lcal = &lrs.calibrated_optics;
                md.push_str(&format!(
                    "- **LR left-wing anchor (`{}`):** `NCC={:.4}`, `pitch={:.2} px`, `height={:.2} px`, `psf=({:.2}, {:.2}) px`, `ds={}x`\n",
                    lcal.anchor_text,
                    lcal.anchor_ncc,
                    lcal.params_full_res.char_pitch_px,
                    lcal.params_full_res.char_height_px,
                    lcal.params_full_res.psf_sigma_x,
                    lcal.params_full_res.psf_sigma_y,
                    lcal.work_downsample
                ));
                if let Some(lrcal) = &lrs.right_calibrated_optics {
                    md.push_str(&format!(
                        "- **LR right-wing anchor (`{}`):** `NCC={:.4}`, `pitch={:.2} px`, `height={:.2} px`, `psf=({:.2}, {:.2}) px`, `ds={}x`\n",
                        lrcal.anchor_text,
                        lrcal.anchor_ncc,
                        lrcal.params_full_res.char_pitch_px,
                        lrcal.params_full_res.char_height_px,
                        lrcal.params_full_res.psf_sigma_x,
                        lrcal.params_full_res.psf_sigma_y,
                        lrcal.work_downsample
                    ));
                }
            }

            md.push_str("\n## Dual-Scan Consensus\n\n");
            md.push_str("| Sweep | Line | Verdict | All Top | All z_gap (NCC) | LR Top | LR z_gap (NCC) |\n");
            md.push_str("|---|---|---|---|---|---|---|\n");
            for c in &report.consensus {
                let lrw = c.lr_top_word.as_deref().unwrap_or("-");
                let lrz = match (c.lr_z_gap, c.lr_ncc) {
                    (Some(z), Some(n)) => format!("{z:+.2} ({n:.4})"),
                    _ => "-".into(),
                };
                md.push_str(&format!(
                    "| `{}` | {} | **{}** | `{}` | {:+.2} ({:.4}) | `{}` | {} |\n",
                    c.sweep_id,
                    c.line_label,
                    c.dual_verdict,
                    c.all_top_word,
                    c.all_z_gap,
                    c.all_ncc,
                    lrw,
                    lrz
                ));
            }

            md.push_str("\n## Top-15 Words per Sweep (Combined Rank)\n\n");
            for (idx, c) in report.consensus.iter().enumerate() {
                let a_sw = &report.all_scan.sweeps[idx];
                let a_map: std::collections::BTreeMap<&str, &nullwake_vision::WordCandidateScore> =
                    a_sw.ranked_words
                        .iter()
                        .map(|w| (w.word.as_str(), w))
                        .collect();
                md.push_str(&format!(
                    "### `{}` ({}) — **{}** (`{} words`, wing=`{}`)\n\n",
                    c.sweep_id, c.line_label, c.dual_verdict, a_sw.tested_words, a_sw.wing
                ));
                md.push_str("| Rank | Word | Mean z_gap | All z_gap (#) | All NCC | All Null μ ± σ (p95) | LR z_gap (#) | LR NCC |\n");
                md.push_str("|---:|---|---:|---|---:|---|---|---:|\n");
                for (r, cw) in c.combined_top_words.iter().enumerate() {
                    let null_str = a_map
                        .get(cw.word.as_str())
                        .map(|w| {
                            format!(
                                "{:.4} ± {:.4} ({:.4})",
                                w.gap_null_stats.mean_ncc,
                                w.gap_null_stats.std_ncc,
                                w.gap_null_stats.p95_ncc
                            )
                        })
                        .unwrap_or_else(|| "-".into());
                    let lr_z_str = match (cw.lr_z_gap, cw.lr_rank) {
                        (Some(z), Some(rk)) => format!("{z:+.2} (#{rk})"),
                        _ => "-".into(),
                    };
                    let lr_ncc_str = cw
                        .lr_ncc
                        .map(|n| format!("{n:.4}"))
                        .unwrap_or_else(|| "-".into());
                    md.push_str(&format!(
                        "| {} | `{}` | {:+.2} | {:+.2} (#{}) | {:.4} | {} | {} | {} |\n",
                        r + 1,
                        cw.word,
                        cw.mean_z_gap,
                        cw.all_z_gap,
                        cw.all_rank,
                        cw.all_ncc,
                        null_str,
                        lr_z_str,
                        lr_ncc_str
                    ));
                }
                md.push('\n');
            }

            let md_path = output.join("m10d_word_sweeps_summary.md");
            fs::write(&md_path, md)?;

            let n_sup = report
                .consensus
                .iter()
                .filter(|c| {
                    c.dual_verdict == "CROSS_SCAN_SUPPORTED" || c.dual_verdict == "SUPPORTED"
                })
                .count();
            let n_con = report
                .consensus
                .iter()
                .filter(|c| c.dual_verdict == "CONTESTED_ABOVE_NOISE")
                .count();
            let n_und = report
                .consensus
                .iter()
                .filter(|c| c.dual_verdict == "UNDERDETERMINED")
                .count();
            println!(
                "OK  sweeps={} supported={} contested={} underdetermined={} all_left_ncc={:.4} all_right_ncc={}",
                report.consensus.len(),
                n_sup,
                n_con,
                n_und,
                report.all_scan.calibrated_optics.anchor_ncc,
                report
                    .all_scan
                    .right_calibrated_optics
                    .as_ref()
                    .map(|r| format!("{:.4}", r.anchor_ncc))
                    .unwrap_or_else(|| "n/a".into())
            );
            for c in &report.consensus {
                println!(
                    "  {}  [{}]  All={} ({:+.2})  LR={} ({})",
                    c.sweep_id,
                    c.dual_verdict,
                    c.all_top_word,
                    c.all_z_gap,
                    c.lr_top_word.as_deref().unwrap_or("-"),
                    c.lr_z_gap
                        .map(|z| format!("{z:+.2}"))
                        .unwrap_or_else(|| "-".into())
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        VisionCommands::CalibrateOptics {
            spec,
            all,
            lr,
            lr_scale,
            output,
        } => {
            use nullwake_vision::{
                run_dual_scan_optics_benchmark, OpticsBenchmarkSpec, SingleScanOpticsReport,
            };
            let opt_spec = OpticsBenchmarkSpec::load_json(&spec).map_err(map_v)?;
            let all_art = read_tiff(&all).map_err(map_v)?;
            let lr_art = match &lr {
                Some(p) => Some(read_tiff(p).map_err(map_v)?),
                None => None,
            };
            fs::create_dir_all(&output)?;
            let report = run_dual_scan_optics_benchmark(
                &opt_spec,
                &all_art.image,
                lr_art.as_ref().map(|a| &a.image),
                lr_scale,
                Some(&output),
            )
            .map_err(map_v)?;

            fs::write(
                output.join("m11a_optics_report.json"),
                serde_json::to_vec_pretty(&report)?,
            )?;

            let mut md = String::new();
            md.push_str(&format!(
                "# M11A Whitened Optics, PSF Inversion & Typeface ID — `{}`\n\n",
                report.experiment_id
            ));
            md.push_str(&format!("- **Spec digest:** `{}`\n\n", report.spec_digest));

            let write_scan = |buf: &mut String, s: &SingleScanOpticsReport| {
                buf.push_str(&format!(
                    "## Scan: `{}` ({}×{}, scale={:.4}×, ds={}×)\n\n",
                    s.scan_label, s.width, s.height, s.scale_vs_all, s.work_downsample
                ));
                buf.push_str(&format!(
                    "- **Left Noise PSD:** tiles=`{}`, var=`{:.6}`, bands low/mid/high=`{:.1}% / {:.1}% / {:.1}%`\n",
                    s.left_noise_psd.tile_count,
                    s.left_noise_psd.total_variance,
                    s.left_noise_psd.low_freq_frac * 100.0,
                    s.left_noise_psd.mid_freq_frac * 100.0,
                    s.left_noise_psd.high_freq_frac * 100.0
                ));
                buf.push_str(&format!(
                    "- **Right Noise PSD:** tiles=`{}`, var=`{:.6}`, bands low/mid/high=`{:.1}% / {:.1}% / {:.1}%`\n",
                    s.right_noise_psd.tile_count,
                    s.right_noise_psd.total_variance,
                    s.right_noise_psd.low_freq_frac * 100.0,
                    s.right_noise_psd.mid_freq_frac * 100.0,
                    s.right_noise_psd.high_freq_frac * 100.0
                ));
                buf.push_str(&format!(
                    "- **Winning Typeface (held-out right anchor):** `{}`\n",
                    s.winning_typeface
                ));
                buf.push_str(&format!(
                    "- **Winning PSF Model (held-out right anchor):** `{}`\n",
                    s.winning_psf_model
                ));
                buf.push_str(&format!(
                    "- **Channel Capacity (isolated A–Z):** `MI={:.3} / {:.3} bits/char`, `acc={:.1}%`, `mean_NN_SNR={:.2}`, `median_pair_SNR={:.2}`\n\n",
                    s.channel_capacity.mutual_information_bits,
                    s.channel_capacity.max_possible_bits,
                    s.channel_capacity.isolated_char_accuracy * 100.0,
                    s.channel_capacity.mean_nearest_neighbor_snr,
                    s.channel_capacity.median_pairwise_snr
                ));

                buf.push_str("### 1947 Typeface Identification (Fit Left → Held-Out Right)\n\n");
                buf.push_str("| Typeface | Fit Raw NCC | Fit Whitened r | Fit SNR | Held-Out Raw NCC | Held-Out Whitened r | Held-Out SNR | Phys PSF (def, mot, ang°, mtf) |\n");
                buf.push_str("|---|---:|---:|---:|---:|---:|---:|---|\n");
                for t in &s.typeface_benchmarks {
                    buf.push_str(&format!(
                        "| `{}` | {:.4} | {:.4} | {:.2} | {:.4} | {:.4} | {:.2} | ({:.2}, {:.2}, {:.0}°, {:.2}) |\n",
                        t.family,
                        t.fit_anchor_raw_ncc,
                        t.fit_anchor_whitened_r,
                        t.fit_anchor_whitened_snr,
                        t.heldout_raw_ncc,
                        t.heldout_whitened_r,
                        t.heldout_whitened_snr,
                        t.physical_psf.defocus_radius_px,
                        t.physical_psf.motion_len_px,
                        t.physical_psf.motion_angle_deg,
                        t.physical_psf.mtf_sigma_px
                    ));
                }

                buf.push_str(
                    "\n### PSF Model Comparison (Out-of-Sample Held-Out Right Anchor)\n\n",
                );
                buf.push_str("| PSF Model | Eff (σx, σy, ang°) | Fit Raw NCC | Fit Whitened r | Fit SNR | Held-Out Raw NCC | Held-Out Whitened r | Held-Out SNR |\n");
                buf.push_str("|---|---|---:|---:|---:|---:|---:|---:|\n");
                for p in &s.psf_comparisons {
                    buf.push_str(&format!(
                        "| `{}` | ({:.2}, {:.2}, {:.0}°) | {:.4} | {:.4} | {:.2} | {:.4} | {:.4} | {:.2} |\n",
                        p.psf_model,
                        p.effective_sigma_x,
                        p.effective_sigma_y,
                        p.effective_angle_deg,
                        p.fit_anchor_raw_ncc,
                        p.fit_anchor_whitened_r,
                        p.fit_anchor_whitened_snr,
                        p.heldout_raw_ncc,
                        p.heldout_whitened_r,
                        p.heldout_whitened_snr
                    ));
                }

                buf.push_str(
                    "\n### Validation Slot: Raw NCC vs. Noise-Whitened Matched Filter\n\n",
                );
                buf.push_str("| Rank | Hypothesis | Text | Raw NCC | Raw z | Whitened r | Whitened SNR | Whitened z | ΔLLR |\n");
                buf.push_str("|---:|---|---|---:|---:|---:|---:|---:|---:|\n");
                for (i, v) in s.validation_checks.iter().enumerate() {
                    buf.push_str(&format!(
                        "| {} | `{}` | `{}` | {:.4} | {:+.2} | {:.4} | {:.2} | {:+.2} | {:.2} |\n",
                        i + 1,
                        v.hypothesis_id,
                        v.text,
                        v.raw_ncc,
                        v.raw_z,
                        v.whitened_r,
                        v.whitened_snr,
                        v.whitened_z,
                        v.log_likelihood_gain
                    ));
                }

                buf.push_str("\n### Most Confusable Letter Pairs (Isolated A–Z)\n\n");
                buf.push_str(
                    &s.channel_capacity
                        .top_confusable_pairs
                        .iter()
                        .map(|(a, b, d)| format!("`{a}↔{b}` ({d:.2}σ)"))
                        .collect::<Vec<_>>()
                        .join(", "),
                );
                buf.push_str("\n\n");
            };

            write_scan(&mut md, &report.all_scan);
            if let Some(lrs) = &report.lr_scan {
                write_scan(&mut md, lrs);
            }
            fs::write(output.join("m11a_optics_summary.md"), md)?;

            let a = &report.all_scan;
            println!(
                "OK  All: typeface={} psf={} MI={:.3}/{:.3}bits acc={:.1}% top_val={} (raw_z={:+.2} wh_z={:+.2})",
                a.winning_typeface,
                a.winning_psf_model,
                a.channel_capacity.mutual_information_bits,
                a.channel_capacity.max_possible_bits,
                a.channel_capacity.isolated_char_accuracy * 100.0,
                a.validation_checks[0].hypothesis_id,
                a.validation_checks[0].raw_z,
                a.validation_checks[0].whitened_z
            );
            if let Some(l) = &report.lr_scan {
                println!(
                    "OK  LR:  typeface={} psf={} MI={:.3}/{:.3}bits acc={:.1}% top_val={} (raw_z={:+.2} wh_z={:+.2})",
                    l.winning_typeface,
                    l.winning_psf_model,
                    l.channel_capacity.mutual_information_bits,
                    l.channel_capacity.max_possible_bits,
                    l.channel_capacity.isolated_char_accuracy * 100.0,
                    l.validation_checks[0].hypothesis_id,
                    l.validation_checks[0].raw_z,
                    l.validation_checks[0].whitened_z
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        VisionCommands::DecodeMlse {
            spec,
            all,
            lr,
            lr_scale,
            case_dir,
            output,
        } => {
            use nullwake_vision::{
                run_m11b_mlse_pipeline, LexiconTrie, MlseDecodeSpec, SingleScanOpticsReport,
            };
            let mlse_spec = MlseDecodeSpec::load_json(&spec).map_err(map_v)?;
            let lex_path = case_dir.join(&mlse_spec.lexicon_relative_path);
            let trie = LexiconTrie::load_file(&lex_path).map_err(map_v)?;
            let all_art = read_tiff(&all).map_err(map_v)?;
            let lr_art = match &lr {
                Some(p) => Some(read_tiff(p).map_err(map_v)?),
                None => None,
            };
            fs::create_dir_all(&output)?;
            let report = run_m11b_mlse_pipeline(
                &mlse_spec,
                &all_art.image,
                lr_art.as_ref().map(|a| &a.image),
                lr_scale,
                &trie,
                Some(&output),
            )
            .map_err(map_v)?;

            fs::write(
                output.join("m11b_mlse_report.json"),
                serde_json::to_vec_pretty(&report)?,
            )?;

            let mut md = String::new();
            md.push_str(&format!(
                "# M11B Identifiability Certificate & ISI-Whitened MLSE — `{}`\n\n",
                report.experiment_id
            ));
            md.push_str(&format!("- **Spec digest:** `{}`\n", report.spec_digest));
            md.push_str(&format!(
                "- **Lexicon:** `{}` (`{} words`, SHA-256 `{}`)\n",
                report.lexicon_relative_path, report.lexicon_word_count, report.lexicon_sha256
            ));
            md.push_str(&format!(
                "- **Entropy gate:** `{:.2} bits` | **Null gate passed:** **{}**\n",
                report.entropy_gate_bits,
                if report.null_gate_passed {
                    "PASS"
                } else {
                    "FAIL"
                }
            ));
            md.push_str(&format!(
                "- **Lag-2 / Lag-1 ISI ratio:** All=`{:.3}`, LR=`{}`\n\n",
                report.lag2_to_lag1_isi_ratio_all,
                report
                    .lag2_to_lag1_isi_ratio_lr
                    .map(|v| format!("{v:.3}"))
                    .unwrap_or_else(|| "n/a".into())
            ));

            let write_prereq = |buf: &mut String, s: &SingleScanOpticsReport| {
                buf.push_str(&format!(
                    "## Prereq Optics (`{}` — ds={}×, winner=`{}` + `{}`, pitch={:.2}, h={:.2}, wr={:.3}, α={:.4}, κ={:.3})\n\n",
                    s.scan_label,
                    s.work_downsample,
                    s.winning_typeface,
                    s.winning_psf_model,
                    s.winning_pitch_work,
                    s.winning_height_work,
                    s.winning_width_ratio,
                    s.winning_alpha,
                    s.anchor_residual_scale_kappa
                ));
                buf.push_str("### Per-Typeface Geometry Fit (Train Left → Val Right)\n\n");
                buf.push_str("| Typeface | Pitch | Height | Width Ratio | Fit SNR | Val Raw NCC | Val Whitened r | Val SNR | Phys PSF (def, mot, ang°, mtf) |\n");
                buf.push_str("|---|---:|---:|---:|---:|---:|---:|---:|---|\n");
                for t in &s.typeface_benchmarks {
                    buf.push_str(&format!(
                        "| `{}` | {:.2} | {:.2} | {:.3} | {:.2} | {:.4} | {:.4} | {:.2} | ({:.2}, {:.2}, {:.0}°, {:.2}) |\n",
                        t.family,
                        t.pitch_px_work,
                        t.height_px_work,
                        t.width_ratio,
                        t.fit_anchor_whitened_snr,
                        t.heldout_raw_ncc,
                        t.heldout_whitened_r,
                        t.heldout_whitened_snr,
                        t.physical_psf.defocus_radius_px,
                        t.physical_psf.motion_len_px,
                        t.physical_psf.motion_angle_deg,
                        t.physical_psf.mtf_sigma_px
                    ));
                }
                buf.push_str("\n### Widened PSF Model Comparison (Radius=");
                buf.push_str(&format!(
                    "{} → {}×{})\n\n",
                    s.physical_psf_kernel.radius,
                    s.physical_psf_kernel.width,
                    s.physical_psf_kernel.height
                ));
                buf.push_str("| PSF Model | Eff (σx, σy, ang°) | Fit Raw NCC | Fit SNR | Val Raw NCC | Val Whitened r | Val SNR |\n");
                buf.push_str("|---|---|---:|---:|---:|---:|---:|\n");
                for p in &s.psf_comparisons {
                    buf.push_str(&format!(
                        "| `{}` | ({:.2}, {:.2}, {:.0}°) | {:.4} | {:.2} | {:.4} | {:.4} | {:.2} |\n",
                        p.psf_model,
                        p.effective_sigma_x,
                        p.effective_sigma_y,
                        p.effective_angle_deg,
                        p.fit_anchor_raw_ncc,
                        p.fit_anchor_whitened_snr,
                        p.heldout_raw_ncc,
                        p.heldout_whitened_r,
                        p.heldout_whitened_snr
                    ));
                }
                if !s.validation_checks.is_empty() {
                    buf.push_str("\n### Untouched Validation Line 2L (zero selection bias)\n\n");
                    buf.push_str(
                        "| Rank | Hypothesis | Raw NCC | Raw z | Whitened r | Whitened z |\n",
                    );
                    buf.push_str("|---:|---|---:|---:|---:|---:|\n");
                    for (i, v) in s.validation_checks.iter().enumerate() {
                        buf.push_str(&format!(
                            "| {} | `{}` | {:.4} | {:+.2} | {:.4} | {:+.2} |\n",
                            i + 1,
                            v.hypothesis_id,
                            v.raw_ncc,
                            v.raw_z,
                            v.whitened_r,
                            v.whitened_z
                        ));
                    }
                }
                if !s.untouched_test_checks.is_empty() {
                    buf.push_str("\n### Untouched 3rd-Split Test Slot (zero fit/val overlap)\n\n");
                    buf.push_str(
                        "| Rank | Hypothesis | Raw NCC | Raw z | Whitened r | Whitened z |\n",
                    );
                    buf.push_str("|---:|---|---:|---:|---:|---:|\n");
                    for (i, v) in s.untouched_test_checks.iter().enumerate() {
                        buf.push_str(&format!(
                            "| {} | `{}` | {:.4} | {:+.2} | {:.4} | {:+.2} |\n",
                            i + 1,
                            v.hypothesis_id,
                            v.raw_ncc,
                            v.raw_z,
                            v.whitened_r,
                            v.whitened_z
                        ));
                    }
                }
                buf.push('\n');
            };

            write_prereq(&mut md, &report.prereq_optics.all_scan);
            if let Some(lrs) = &report.prereq_optics.lr_scan {
                write_prereq(&mut md, lrs);
            }

            md.push_str("## Mode A — Identifiability Certificate Summary (Zero Lexicon Prior)\n\n");
            md.push_str("| Line ID | Kind | Cols | >99% (All/Let) | <2b Agreed (All/Let) | H_all (full/let) | H_lr (full/let) | Anchor Match | Consensus Mode A (`?` = UNDETERMINED) |\n");
            md.push_str("|---|---|---:|---|---|---|---|---:|---|\n");
            for c in &report.certificates {
                let hl = match (c.mean_entropy_lr_bits, c.mean_letter_entropy_lr_bits) {
                    (Some(a), Some(b)) => format!("{a:.2} / {b:.2}"),
                    _ => "-".into(),
                };
                let am = c
                    .anchor_char_match_rate
                    .map(|v| format!("{:.1}%", v * 100.0))
                    .unwrap_or_else(|| "-".into());
                md.push_str(&format!(
                    "| `{}` | `{}` | {} | {} / {} | {} / {} | {:.2} / {:.2} | {} | {} | `{}` |\n",
                    c.line_id,
                    c.control_kind,
                    c.total_columns,
                    c.determined_99_all,
                    c.determined_99_letters,
                    c.low_entropy_agreed_all,
                    c.low_entropy_agreed_letters,
                    c.mean_entropy_all_bits,
                    c.mean_letter_entropy_all_bits,
                    hl,
                    am,
                    c.consensus_mode_a_text
                ));
            }

            md.push_str("\n## Mode A — Raw Single-Scan Marginals\n\n");
            for c in &report.certificates {
                md.push_str(&format!(
                    "- **`{}`** (`{}`):\n  - `All`: `{}`\n",
                    c.line_id, c.control_kind, c.all_marginal_text
                ));
                if let Some(lt) = &c.lr_marginal_text {
                    md.push_str(&format!("  - `LR `: `{lt}`\n"));
                }
            }

            md.push_str("\n## Mode B — Hard-Gated Lexicon Beam Search (UPPER = OPTICALLY_READ, lower = LEXICON_INFERRED)\n\n");
            md.push_str("| Line ID | Gate Status | Read/Inferred | log10 BF (#1 vs #2) | Annotated Reading |\n");
            md.push_str("|---|---|---|---:|---|\n");
            for m in &report.mode_b_results {
                md.push_str(&format!(
                    "| `{}` | **{}** | {} / {} | {:.2} | `{}` |\n",
                    m.line_id,
                    m.gate_status,
                    m.optically_read_letter_cols,
                    m.lexicon_inferred_letter_cols,
                    m.log10_bf_top1_vs_top2,
                    m.annotated_text
                ));
            }

            md.push_str("\n### Mode B Per-Column Entropy Ledger (Mode A entropy beside every character)\n\n");
            for m in &report.mode_b_results {
                md.push_str(&format!("#### `{}` — `{}`\n\n", m.line_id, m.gate_status));
                md.push_str("| Col | Mode B | Mode A | H_all | H_lr | Agreed | Attribution |\n");
                md.push_str("|---:|---|---|---:|---:|---|---|\n");
                for col in &m.columns {
                    let hlr = col
                        .mode_a_entropy_lr
                        .map(|v| format!("{v:.2}"))
                        .unwrap_or_else(|| "-".into());
                    md.push_str(&format!(
                        "| {} | `{}` | `{}` | {:.2} | {} | {} | `{}` |\n",
                        col.col_index,
                        col.mode_b_char,
                        col.mode_a_char,
                        col.mode_a_entropy_all,
                        hlr,
                        if col.dual_scan_agreed { "yes" } else { "no" },
                        col.attribution
                    ));
                }
                md.push('\n');
            }

            fs::write(output.join("m11b_identifiability_certificate.md"), md)?;

            println!(
                "OK  null_gate={} lines={} lag2/lag1_all={:.3} all_winner={}({}) kappa={:.3}",
                if report.null_gate_passed {
                    "PASS"
                } else {
                    "FAIL"
                },
                report.certificates.len(),
                report.lag2_to_lag1_isi_ratio_all,
                report.prereq_optics.all_scan.winning_typeface,
                report.prereq_optics.all_scan.winning_psf_model,
                report.prereq_optics.all_scan.anchor_residual_scale_kappa
            );
            for c in &report.certificates {
                println!(
                    "  {} [{}] >99%_let={} <2b_let={} H_all={:.2}b H_let_all={:.2}b anchor={} consensus=\"{}\"",
                    c.line_id,
                    c.control_kind,
                    c.determined_99_letters,
                    c.low_entropy_agreed_letters,
                    c.mean_entropy_all_bits,
                    c.mean_letter_entropy_all_bits,
                    c.anchor_char_match_rate
                        .map(|v| format!("{:.0}%", v * 100.0))
                        .unwrap_or_else(|| "-".into()),
                    c.consensus_mode_a_text
                );
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn run_voynich(command: VoynichCommands) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_voynich::{
        assess_witness_pair_independence, validate_corpus_on_disk, VoynichCorpusCatalog,
    };

    fn map_err(err: nullwake_voynich::VoynichError) -> NullwakeError {
        NullwakeError::Validation(err.to_string())
    }

    fn resolve_case_root(case_dir: Option<PathBuf>) -> PathBuf {
        case_dir.unwrap_or_else(|| PathBuf::from("cases").join("CASE-002-VOYNICH"))
    }

    fn load_catalog(case_root: &Path) -> std::result::Result<VoynichCorpusCatalog, NullwakeError> {
        let path = case_root.join("corpus_catalog.json");
        VoynichCorpusCatalog::load_json(&path).map_err(map_err)
    }

    fn load_catalog_and_data_root(
        catalog_opt: Option<PathBuf>,
        case_root: &Path,
    ) -> std::result::Result<(VoynichCorpusCatalog, PathBuf), NullwakeError> {
        match catalog_opt {
            Some(path) => {
                let data_root = path
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| case_root.to_path_buf());
                let cat = VoynichCorpusCatalog::load_json(&path).map_err(map_err)?;
                Ok((cat, data_root))
            }
            None => {
                let cat = load_catalog(case_root)?;
                Ok((cat, case_root.to_path_buf()))
            }
        }
    }

    match command {
        VoynichCommands::ListSources { case_dir } => {
            let root = resolve_case_root(case_dir);
            let cat = load_catalog(&root)?;
            for s in cat.sources.values() {
                let kind = serde_json::to_value(s.kind)
                    .ok()
                    .and_then(|v| v.as_str().map(|x| x.to_string()))
                    .unwrap_or_else(|| format!("{:?}", s.kind));
                let lic = serde_json::to_value(s.license_status)
                    .ok()
                    .and_then(|v| v.as_str().map(|x| x.to_string()))
                    .unwrap_or_else(|| format!("{:?}", s.license_status));
                println!(
                    "{}\t{}\t{}\t{}\t{}",
                    s.source_id,
                    kind,
                    lic,
                    s.content_sha256.as_deref().unwrap_or("-"),
                    s.title
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::InspectWitness { witness, case_dir } => {
            let root = resolve_case_root(case_dir);
            let cat = load_catalog(&root)?;
            let w = cat
                .witnesses
                .get(&witness)
                .ok_or_else(|| NullwakeError::Validation(format!("unknown witness '{witness}'")))?;
            println!("{}", serde_json::to_string_pretty(w)?);
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::ValidateCorpus { case_dir } => {
            let root = resolve_case_root(case_dir);
            let cat = load_catalog(&root)?;
            let report = validate_corpus_on_disk(&cat, &root).map_err(map_err)?;
            println!(
                "OK  corpus_id={} digest={} sources={} witnesses={} profiles={} lines={} coverage_diffs={}",
                cat.corpus_id,
                report.catalog_digest,
                report.verified_sources,
                report.verified_witnesses,
                report.verified_profiles,
                report.total_parsed_lines,
                report.coverage_differences.len()
            );
            for diff in &report.coverage_differences {
                println!(
                    "  coverage_diff folio={} counts={:?}",
                    diff.folio_id, diff.witness_line_counts
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::Normalize {
            witness,
            profile,
            case_dir,
            output,
        } => {
            let root = resolve_case_root(case_dir);
            let cat = load_catalog(&root)?;
            let doc = cat
                .normalize_witness(&root, &witness, &profile)
                .map_err(map_err)?;
            let out_path = output.unwrap_or_else(|| {
                PathBuf::from("runs")
                    .join("CASE-002-VOYNICH")
                    .join("normalized")
                    .join(format!("{witness}_{profile}.json"))
            });
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&out_path, serde_json::to_vec_pretty(&doc)?)?;
            println!(
                "OK  witness={} profile={} profile_digest={} lines={} uncertainty_markers={} output_digest={} path={}",
                doc.witness_id,
                doc.profile_id,
                doc.profile_digest,
                doc.total_lines,
                doc.total_uncertainty_markers,
                doc.output_digest,
                out_path.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::Provenance { case_dir } => {
            let root = resolve_case_root(case_dir);
            let cat = load_catalog(&root)?;
            let mut pairs = Vec::new();
            let ids: Vec<String> = cat.witnesses.keys().cloned().collect();
            for i in 0..ids.len() {
                for j in (i + 1)..ids.len() {
                    pairs.push(
                        assess_witness_pair_independence(&ids[i], &ids[j], &cat.witnesses)
                            .map_err(map_err)?,
                    );
                }
            }
            let summary = serde_json::json!({
                "corpus_id": cat.corpus_id,
                "catalog_digest": cat.catalog_digest,
                "trust_limitation": cat.trust_limitation,
                "sources": cat.sources.values().collect::<Vec<_>>(),
                "witnesses": cat.witnesses.values().collect::<Vec<_>>(),
                "pairwise_independence": pairs,
            });
            println!("{}", serde_json::to_string_pretty(&summary)?);
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::ListHypotheses { case_dir } => {
            use nullwake_research::HypothesisRegistry;
            let root = resolve_case_root(case_dir);
            let reg = HypothesisRegistry::load_json(
                &root.join("hypotheses").join("hypothesis_registry.json"),
            )
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            for h in reg.list() {
                println!(
                    "{}\t{}\t{}\tpredictions={}",
                    h.hypothesis_id,
                    h.mechanism_family,
                    h.content_digest.as_deref().unwrap_or("-"),
                    h.measurable_predictions.len()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::InspectHypothesis {
            hypothesis,
            case_dir,
        } => {
            use nullwake_research::HypothesisRegistry;
            let root = resolve_case_root(case_dir);
            let reg = HypothesisRegistry::load_json(
                &root.join("hypotheses").join("hypothesis_registry.json"),
            )
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let h = reg.get(&hypothesis).ok_or_else(|| {
                NullwakeError::Validation(format!("unknown hypothesis '{hypothesis}'"))
            })?;
            println!("{}", serde_json::to_string_pretty(h)?);
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::ValidateExperiment { spec } => {
            use nullwake_research::LockedExperimentDefinition;
            let loaded = LockedExperimentDefinition::load_json(&spec)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let digest = match loaded.lock_digest {
                Some(_) => loaded
                    .verify_lock_digest()
                    .map_err(|e| NullwakeError::Validation(e.to_string()))?,
                None => loaded
                    .compute_digest()
                    .map_err(|e| NullwakeError::Validation(e.to_string()))?,
            };
            println!(
                "OK  experiment_id={} state={:?} locked={} digest={}",
                loaded.experiment_id,
                loaded.lifecycle_state,
                loaded.lock_digest.is_some(),
                digest
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::LockExperiment {
            spec,
            output,
            reason,
            actor,
        } => {
            use nullwake_research::{ExperimentLifecycleState, LockedExperimentDefinition};
            let loaded = LockedExperimentDefinition::load_json(&spec)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let registered = match loaded.lifecycle_state {
                ExperimentLifecycleState::Draft => loaded
                    .register(reason.clone(), actor.clone(), None)
                    .map_err(|e| NullwakeError::Validation(e.to_string()))?,
                ExperimentLifecycleState::Registered => loaded,
                other => {
                    return Err(NullwakeError::Validation(format!(
                        "cannot lock experiment in state {:?}; create a revision instead",
                        other
                    )));
                }
            };
            let locked = registered
                .lock(reason, actor, None)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            locked
                .write_locked_no_overwrite(&output)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            println!(
                "OK  experiment_id={} state={:?} lock_digest={} path={}",
                locked.experiment_id,
                locked.lifecycle_state,
                locked.lock_digest.as_deref().unwrap_or("-"),
                output.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::RunBaseline {
            spec,
            case_dir,
            output,
        } => {
            use nullwake_research::{HypothesisRegistry, LockedExperimentDefinition};
            use nullwake_voynich::run_locked_baseline_experiment;
            let root = resolve_case_root(case_dir);
            let exp = LockedExperimentDefinition::load_json(&spec)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let catalog = load_catalog(&root)?;
            let hypotheses = HypothesisRegistry::load_json(
                &root.join("hypotheses").join("hypothesis_registry.json"),
            )
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let report = run_locked_baseline_experiment(&exp, &catalog, &hypotheses, &root)
                .map_err(map_err)?;
            let out_path = output.unwrap_or_else(|| {
                PathBuf::from("runs")
                    .join("CASE-002-VOYNICH")
                    .join("baselines")
                    .join(format!("{}_report.json", exp.experiment_id))
            });
            report.write_json(&out_path).map_err(map_err)?;
            println!(
                "OK  experiment_id={} lock_digest={} baselines={} comparisons={} outcome={:?} report_digest={} path={}",
                report.experiment_id,
                report.experiment_lock_digest,
                report.witness_baselines.len(),
                report.witness_comparisons.len(),
                report.outcome_classification,
                report.report_digest,
                out_path.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::InspectReport { report } => {
            use nullwake_voynich::VoynichBaselineReport;
            let loaded = VoynichBaselineReport::load_json(&report).map_err(map_err)?;
            println!("{}", serde_json::to_string_pretty(&loaded)?);
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::CreatePartition {
            partition_id,
            grouping,
            dev,
            val,
            held_out,
            case_dir,
            output,
            note,
            catalog: catalog_path,
            enforce,
            allow_unknown,
        } => {
            use nullwake_research::{
                GroupingConstraint, PartitionGroupingRule, PartitionItem, PartitionManifest,
                PartitionRole, UnknownGroupPolicy, PARTITION_MANIFEST_SCHEMA_VERSION,
            };
            use nullwake_voynich::{validate_partition_against_corpus, FolioId, GroupResolution};
            use std::collections::BTreeMap;

            let root = resolve_case_root(case_dir);
            let (catalog, _) = load_catalog_and_data_root(catalog_path, &root)?;
            let catalog_digest = catalog.verify_embedded_digest().map_err(map_err)?;

            let grouping_rule = match grouping.as_str() {
                "section_level" => PartitionGroupingRule::SectionLevel,
                "folio_level" => PartitionGroupingRule::FolioLevel,
                other => {
                    return Err(NullwakeError::Validation(format!(
                        "unsupported grouping rule '{other}'; expected section_level or folio_level"
                    )));
                }
            };

            let mut enforced_groupings = Vec::new();
            if let Some(raw_enf) = enforce {
                for tok in raw_enf
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                {
                    let c = match tok {
                        "folio" => GroupingConstraint::Folio,
                        "bifolium" => GroupingConstraint::Bifolium,
                        "quire" => GroupingConstraint::Quire,
                        "section" => GroupingConstraint::Section,
                        "scribal_hand" => GroupingConstraint::ScribalHand,
                        "currier_language" => GroupingConstraint::CurrierLanguage,
                        other => {
                            return Err(NullwakeError::Validation(format!(
                                "unknown grouping constraint '{other}'"
                            )));
                        }
                    };
                    enforced_groupings.push(c);
                }
            }
            let unknown_group_policy = if allow_unknown {
                Some(UnknownGroupPolicy::AllowExplicitUnknown)
            } else if !enforced_groupings.is_empty() {
                Some(UnknownGroupPolicy::RejectUnknown)
            } else {
                None
            };

            let parse_items =
                |raw: &str| -> std::result::Result<Vec<PartitionItem>, NullwakeError> {
                    let mut items = Vec::new();
                    for token in raw.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        let fid = FolioId::new(token).map_err(map_err)?;
                        let meta = catalog.folios.get(&fid).ok_or_else(|| {
                            NullwakeError::Validation(format!(
                                "unknown folio '{}' not present in corpus catalog",
                                token
                            ))
                        })?;
                        let group_key = if grouping_rule == PartitionGroupingRule::SectionLevel {
                            serde_json::to_value(meta.section)
                                .ok()
                                .and_then(|v| v.as_str().map(|s| s.to_string()))
                                .unwrap_or_else(|| format!("{:?}", meta.section))
                        } else {
                            fid.as_str().to_string()
                        };
                        let witness_ids: Vec<String> = catalog
                            .witnesses
                            .iter()
                            .filter(|(_, w)| w.covered_folios.contains(&fid))
                            .map(|(wid, _)| wid.clone())
                            .collect();
                        let mut declared_groups = BTreeMap::new();
                        for c in &enforced_groupings {
                            if let GroupResolution::Known(val) = meta.resolved_group_value(*c) {
                                declared_groups.insert(*c, val);
                            }
                        }
                        items.push(PartitionItem {
                            unit_id: fid.as_str().to_string(),
                            group_key,
                            witness_ids,
                            declared_groups,
                        });
                    }
                    Ok(items)
                };

            let mut partitions = BTreeMap::new();
            partitions.insert(PartitionRole::Development, parse_items(&dev)?);
            if let Some(val_raw) = val {
                let val_items = parse_items(&val_raw)?;
                if !val_items.is_empty() {
                    partitions.insert(PartitionRole::Validation, val_items);
                }
            }
            partitions.insert(PartitionRole::HeldOut, parse_items(&held_out)?);

            let notes = note.into_iter().collect();
            let manifest = PartitionManifest {
                schema_version: PARTITION_MANIFEST_SCHEMA_VERSION.into(),
                case_id: catalog.case_id.clone(),
                partition_id,
                grouping_rule,
                corpus_catalog_digest: catalog_digest,
                partitions,
                notes,
                enforced_groupings,
                unknown_group_policy,
                partition_digest: None,
            }
            .with_digest()
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;

            let summary =
                validate_partition_against_corpus(&manifest, &catalog).map_err(map_err)?;
            manifest
                .write_json(&output)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            println!(
                "OK  partition_id={} grouping={:?} enforced={} total_folios={} digest={} path={}",
                summary.partition_id,
                summary.grouping_rule,
                summary.enforced_groupings.len(),
                summary.total_folios,
                summary.partition_digest,
                output.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::ValidatePartition {
            partition,
            case_dir,
            catalog: catalog_path,
        } => {
            use nullwake_research::PartitionManifest;
            use nullwake_voynich::validate_partition_against_corpus;

            let root = resolve_case_root(case_dir);
            let (catalog, _) = load_catalog_and_data_root(catalog_path, &root)?;
            let loaded = PartitionManifest::load_json(&partition)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let summary = validate_partition_against_corpus(&loaded, &catalog).map_err(map_err)?;
            println!(
                "OK  partition_id={} grouping={:?} total_folios={} digest={}",
                summary.partition_id,
                summary.grouping_rule,
                summary.total_folios,
                summary.partition_digest
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::RunHeldOut {
            spec,
            partition,
            case_dir,
            output,
            manifest_output,
            timestamp_utc,
        } => {
            use nullwake_research::{
                HypothesisRegistry, LockedExperimentDefinition, PartitionManifest,
                VolatileExecutionInfo,
            };
            use nullwake_voynich::run_held_out_experiment;

            let root = resolve_case_root(case_dir);
            let exp = LockedExperimentDefinition::load_json(&spec)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let part = PartitionManifest::load_json(&partition)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let catalog = load_catalog(&root)?;
            let hypotheses = HypothesisRegistry::load_json(
                &root.join("hypotheses").join("hypothesis_registry.json"),
            )
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;

            let now_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let executed_at_utc = timestamp_utc.unwrap_or_else(|| format!("unix:{now_secs}"));
            let git_commit = std::process::Command::new("git")
                .args(["rev-parse", "--short", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let volatile = VolatileExecutionInfo {
                executed_at_utc,
                os: std::env::consts::OS.to_string(),
                arch: std::env::consts::ARCH.to_string(),
                host_label: std::env::var("COMPUTERNAME")
                    .or_else(|_| std::env::var("HOSTNAME"))
                    .ok(),
                git_commit,
                tool_command: Some("nullwake voynich run-held-out".into()),
            };

            let (report, repro_manifest) =
                run_held_out_experiment(&exp, &catalog, &hypotheses, &part, &root, volatile)
                    .map_err(map_err)?;

            let default_dir = PathBuf::from("runs")
                .join("CASE-002-VOYNICH")
                .join("held_out");
            let report_path = output
                .unwrap_or_else(|| default_dir.join(format!("{}_report.json", exp.experiment_id)));
            let manifest_path = manifest_output.unwrap_or_else(|| {
                report_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(format!(
                        "{}_reproducibility_manifest.json",
                        exp.experiment_id
                    ))
            });

            report.write_json(&report_path).map_err(map_err)?;
            repro_manifest
                .write_json(&manifest_path)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;

            println!(
                "OK  experiment_id={} outcome={:?} partition={} report_digest={} manifest_deterministic_digest={} report={} manifest={}",
                report.experiment_id,
                report.evaluation_results.outcome_classification,
                report.partition_id,
                report.report_digest.as_deref().unwrap_or("-"),
                repro_manifest.deterministic_digest.as_deref().unwrap_or("-"),
                report_path.display(),
                manifest_path.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::VerifyReport {
            spec,
            partition,
            report,
            manifest,
            case_dir,
        } => {
            use nullwake_research::{
                ExperimentReproducibilityManifest, HypothesisRegistry, LockedExperimentDefinition,
                PartitionManifest,
            };
            use nullwake_voynich::{verify_held_out_bundle, HeldOutEvaluationReport};

            let root = resolve_case_root(case_dir);
            let exp = LockedExperimentDefinition::load_json(&spec)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let part = PartitionManifest::load_json(&partition)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let catalog = load_catalog(&root)?;
            let hypotheses = HypothesisRegistry::load_json(
                &root.join("hypotheses").join("hypothesis_registry.json"),
            )
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let stored_report = HeldOutEvaluationReport::load_json(&report).map_err(map_err)?;
            let stored_manifest = ExperimentReproducibilityManifest::load_json(&manifest)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;

            let verification = verify_held_out_bundle(
                &exp,
                &catalog,
                &hypotheses,
                &part,
                &root,
                &stored_report,
                &stored_manifest,
            )
            .map_err(map_err)?;

            println!(
                "OK  verified={} experiment_id={} lock_digest={} partition_digest={} report_digest={} manifest_deterministic_digest={}",
                verification.verified,
                verification.experiment_id,
                verification.recomputed_lock_digest,
                verification.recomputed_partition_digest,
                verification.recomputed_report_digest,
                verification.recomputed_manifest_deterministic_digest
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::InspectManifest { manifest } => {
            use nullwake_research::ExperimentReproducibilityManifest;
            let loaded = ExperimentReproducibilityManifest::load_json(&manifest)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            println!("{}", serde_json::to_string_pretty(&loaded)?);
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::EvaluateCorpus {
            catalog: catalog_path,
            partition,
            spec,
            case_dir,
            bootstrap_seed,
            bootstrap_replicates,
            output,
            manifest_output,
            timestamp_utc,
            dev_val_only,
        } => {
            use nullwake_research::{
                HypothesisRegistry, LockedExperimentDefinition, PartitionManifest,
                VolatileExecutionInfo,
            };
            use nullwake_voynich::{
                DevelopmentValidationView, EvaluationConfig, LockedHeldOutEvaluationRunner,
                EVALUATION_PROTOCOL_VERSION,
            };

            let root = resolve_case_root(case_dir);
            let (catalog, data_root) = load_catalog_and_data_root(catalog_path, &root)?;
            let part = PartitionManifest::load_json(&partition)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let config = EvaluationConfig {
                protocol_version: EVALUATION_PROTOCOL_VERSION.into(),
                bootstrap_seed,
                bootstrap_replicates,
                smoothing_alpha_milli: 0,
                ngram_orders: vec![2, 3],
            };

            if dev_val_only {
                let witness_ids: Vec<String> = catalog.witnesses.keys().cloned().collect();
                let profile_ids: Vec<String> =
                    catalog.normalization_profiles.keys().cloned().collect();
                let view = DevelopmentValidationView::load(
                    &catalog,
                    &part,
                    &data_root,
                    &witness_ids,
                    &profile_ids,
                )
                .map_err(map_err)?;
                let res = view.evaluate_dev_val(&catalog, &config).map_err(map_err)?;
                if let Some(out_path) = output {
                    if let Some(parent) = out_path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(&out_path, serde_json::to_vec_pretty(&res)?)?;
                }
                println!(
                    "OK  mode=dev_val_only partition_id={} held_out_excluded={} roles_evaluated={} partition_digest={}",
                    res.partition_id,
                    res.held_out_excluded_count,
                    res.per_role_metrics.len(),
                    res.partition_digest
                );
                return Ok(ExitCode::SUCCESS);
            }

            let spec_path = spec.ok_or_else(|| {
                NullwakeError::Validation(
                    "locked evaluation requires --spec <PATH> (or pass --dev-val-only)".into(),
                )
            })?;
            let exp = LockedExperimentDefinition::load_json(&spec_path)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let hypotheses = HypothesisRegistry::load_json(
                &root.join("hypotheses").join("hypothesis_registry.json"),
            )
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;

            let now_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let executed_at_utc = timestamp_utc.unwrap_or_else(|| format!("unix:{now_secs}"));
            let git_commit = std::process::Command::new("git")
                .args(["rev-parse", "--short", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let volatile = VolatileExecutionInfo {
                executed_at_utc,
                os: std::env::consts::OS.to_string(),
                arch: std::env::consts::ARCH.to_string(),
                host_label: std::env::var("COMPUTERNAME")
                    .or_else(|_| std::env::var("HOSTNAME"))
                    .ok(),
                git_commit,
                tool_command: Some("nullwake voynich evaluate-corpus".into()),
            };

            let (report, manifest) = LockedHeldOutEvaluationRunner::execute(
                &exp,
                &catalog,
                &hypotheses,
                &part,
                &data_root,
                &config,
                volatile,
            )
            .map_err(map_err)?;

            let default_dir = PathBuf::from("runs")
                .join("CASE-002-VOYNICH")
                .join("research_eval");
            let report_path = output
                .unwrap_or_else(|| default_dir.join(format!("{}_report.json", exp.experiment_id)));
            let manifest_path = manifest_output.unwrap_or_else(|| {
                report_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(format!(
                        "{}_reproducibility_manifest.json",
                        exp.experiment_id
                    ))
            });

            report.write_json(&report_path).map_err(map_err)?;
            manifest
                .write_json(&manifest_path)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;

            println!(
                "OK  experiment_id={} outcome={:?} partition={} report_digest={} manifest_deterministic_digest={} report={} manifest={}",
                report.experiment_id,
                report.outcome_classification,
                report.partition_summary.partition_id,
                report.report_digest.as_deref().unwrap_or("-"),
                manifest.deterministic_digest.as_deref().unwrap_or("-"),
                report_path.display(),
                manifest_path.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::RunComparative {
            catalog: catalog_path,
            partition,
            spec,
            case_dir,
            output,
            manifest_output,
            timestamp_utc,
        } => {
            use nullwake_research::{
                HypothesisRegistry, LockedExperimentDefinition, PartitionManifest,
                VolatileExecutionInfo,
            };
            use nullwake_voynich::run_m8c_comparative_experiment;

            let root = resolve_case_root(case_dir);
            let default_cat = root
                .join("research_corpus")
                .join("corpus_catalog_m8b_v1.json");
            let (catalog, data_root) =
                load_catalog_and_data_root(Some(catalog_path.unwrap_or(default_cat)), &root)?;
            let part = PartitionManifest::load_json(&partition)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let exp = LockedExperimentDefinition::load_json(&spec)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let hypotheses = HypothesisRegistry::load_json(
                &root.join("hypotheses").join("hypothesis_registry.json"),
            )
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;

            let now_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let executed_at_utc = timestamp_utc.unwrap_or_else(|| format!("unix:{now_secs}"));
            let git_commit = std::process::Command::new("git")
                .args(["rev-parse", "--short", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let volatile = VolatileExecutionInfo {
                executed_at_utc,
                os: std::env::consts::OS.to_string(),
                arch: std::env::consts::ARCH.to_string(),
                host_label: std::env::var("COMPUTERNAME")
                    .or_else(|_| std::env::var("HOSTNAME"))
                    .ok(),
                git_commit,
                tool_command: Some("nullwake voynich run-comparative".into()),
            };

            let (report, manifest) = run_m8c_comparative_experiment(
                &exp,
                &catalog,
                &hypotheses,
                &part,
                &data_root,
                volatile,
            )
            .map_err(map_err)?;

            let default_dir = PathBuf::from("runs")
                .join("CASE-002-VOYNICH")
                .join("comparative");
            let report_path = output
                .unwrap_or_else(|| default_dir.join(format!("{}_report.json", exp.experiment_id)));
            let manifest_path = manifest_output.unwrap_or_else(|| {
                report_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(format!(
                        "{}_reproducibility_manifest.json",
                        exp.experiment_id
                    ))
            });

            report.write_json(&report_path).map_err(map_err)?;
            manifest
                .write_json(&manifest_path)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;

            println!(
                "OK  experiment_id={} selected_h1={} outcome={:?} report_digest={} manifest_deterministic_digest={} report={} manifest={}",
                report.experiment_id,
                report.stage_b_selected_h1_id,
                report.outcome_classification,
                report.report_digest.as_deref().unwrap_or("-"),
                manifest.deterministic_digest.as_deref().unwrap_or("-"),
                report_path.display(),
                manifest_path.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::VerifyComparative {
            catalog: catalog_path,
            partition,
            spec,
            report,
            manifest,
            case_dir,
        } => {
            use nullwake_research::{
                ExperimentReproducibilityManifest, HypothesisRegistry, LockedExperimentDefinition,
                PartitionManifest,
            };
            use nullwake_voynich::{verify_m8c_comparative_bundle, ComparativeExperimentReport};

            let root = resolve_case_root(case_dir);
            let default_cat = root
                .join("research_corpus")
                .join("corpus_catalog_m8b_v1.json");
            let (catalog, data_root) =
                load_catalog_and_data_root(Some(catalog_path.unwrap_or(default_cat)), &root)?;
            let part = PartitionManifest::load_json(&partition)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let exp = LockedExperimentDefinition::load_json(&spec)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let hypotheses = HypothesisRegistry::load_json(
                &root.join("hypotheses").join("hypothesis_registry.json"),
            )
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;
            let stored_report = ComparativeExperimentReport::load_json(&report).map_err(map_err)?;
            let stored_manifest = ExperimentReproducibilityManifest::load_json(&manifest)
                .map_err(|e| NullwakeError::Validation(e.to_string()))?;

            verify_m8c_comparative_bundle(
                &exp,
                &catalog,
                &hypotheses,
                &part,
                &data_root,
                &stored_report,
                &stored_manifest,
            )
            .map_err(map_err)?;

            println!(
                "OK  verified=true experiment_id={} selected_h1={} report_digest={} manifest_deterministic_digest={}",
                stored_report.experiment_id,
                stored_report.stage_b_selected_h1_id,
                stored_report.report_digest.as_deref().unwrap_or("-"),
                stored_manifest.deterministic_digest.as_deref().unwrap_or("-")
            );
            Ok(ExitCode::SUCCESS)
        }
        VoynichCommands::RunM8dAblation {
            catalog,
            partition,
            spec,
            hypotheses,
            case_dir,
            output,
            manifest_output,
            timestamp_utc,
        } => run_m8d_ablation_cmd(
            catalog,
            partition,
            spec,
            hypotheses,
            case_dir,
            output,
            manifest_output,
            timestamp_utc,
        ),
        VoynichCommands::VerifyM8dAblation {
            catalog,
            partition,
            spec,
            hypotheses,
            report,
            manifest,
            case_dir,
        } => verify_m8d_ablation_cmd(
            catalog, partition, spec, hypotheses, report, manifest, case_dir,
        ),
        VoynichCommands::RunM8d1DoseResponse {
            catalog,
            partition,
            spec,
            hypotheses,
            case_dir,
            output,
            manifest_output,
            timestamp_utc,
        } => run_m8d1_dose_response_cmd(
            catalog,
            partition,
            spec,
            hypotheses,
            case_dir,
            output,
            manifest_output,
            timestamp_utc,
        ),
        VoynichCommands::VerifyM8d1DoseResponse {
            catalog,
            partition,
            spec,
            hypotheses,
            report,
            manifest,
            case_dir,
        } => verify_m8d1_dose_response_cmd(
            catalog, partition, spec, hypotheses, report, manifest, case_dir,
        ),
        VoynichCommands::CheckM8eCorpus {
            catalog,
            partition,
            corpus_root,
            exposure_inventory,
            primary_witness,
            allow_synthetic_fixture,
        } => check_m8e_corpus_cmd(
            catalog,
            partition,
            corpus_root,
            exposure_inventory,
            primary_witness,
            allow_synthetic_fixture,
        ),
        VoynichCommands::BindM8eSpec {
            protocol_spec,
            catalog,
            partition,
            primary_witness,
            experiment_id,
            timestamp_utc,
            output,
        } => bind_m8e_spec_cmd(
            protocol_spec,
            catalog,
            partition,
            primary_witness,
            experiment_id,
            timestamp_utc,
            output,
        ),
        VoynichCommands::RunM8eEval {
            package,
            exposure_inventory,
            spec,
            catalog,
            partition,
            corpus_root,
            primary_witness,
            allow_synthetic_fixture,
            report_out,
            manifest_out,
            timestamp_utc,
        } => run_m8e_eval_cmd(
            package,
            exposure_inventory,
            spec,
            catalog,
            partition,
            corpus_root,
            primary_witness,
            allow_synthetic_fixture,
            report_out,
            manifest_out,
            timestamp_utc,
        ),
        VoynichCommands::VerifyM8eEval {
            package,
            exposure_inventory,
            spec,
            catalog,
            partition,
            corpus_root,
            primary_witness,
            allow_synthetic_fixture,
            report,
            manifest,
        } => verify_m8e_eval_cmd(
            package,
            exposure_inventory,
            spec,
            catalog,
            partition,
            corpus_root,
            primary_witness,
            allow_synthetic_fixture,
            report,
            manifest,
        ),
        VoynichCommands::BuildM8ePackage {
            research_dir,
            output,
            expected_package_digest,
            overwrite,
        } => build_m8e_package_cmd(research_dir, output, expected_package_digest, overwrite),
        VoynichCommands::RunM9bNaibbeHybrid {
            catalog,
            partition,
            spec,
            hypotheses,
            case_dir,
            output,
            manifest_output,
            timestamp_utc,
        } => run_m9b_naibbe_hybrid_cmd(
            catalog,
            partition,
            spec,
            hypotheses,
            case_dir,
            output,
            manifest_output,
            timestamp_utc,
        ),
        VoynichCommands::VerifyM9bNaibbeHybrid {
            catalog,
            partition,
            spec,
            hypotheses,
            report,
            manifest,
            case_dir,
        } => verify_m9b_naibbe_hybrid_cmd(
            catalog, partition, spec, hypotheses, report, manifest, case_dir,
        ),
        VoynichCommands::RunM9aChordWheel {
            catalog,
            partition,
            spec,
            hypotheses,
            case_dir,
            output,
            manifest_output,
            timestamp_utc,
        } => run_m9a_chord_wheel_cmd(
            catalog,
            partition,
            spec,
            hypotheses,
            case_dir,
            output,
            manifest_output,
            timestamp_utc,
        ),
        VoynichCommands::VerifyM9aChordWheel {
            catalog,
            partition,
            spec,
            hypotheses,
            report,
            manifest,
            case_dir,
        } => verify_m9a_chord_wheel_cmd(
            catalog, partition, spec, hypotheses, report, manifest, case_dir,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_m8d_ablation_cmd(
    catalog_path: Option<PathBuf>,
    partition: PathBuf,
    spec: PathBuf,
    hyp_path: Option<PathBuf>,
    case_dir: Option<PathBuf>,
    output: Option<PathBuf>,
    manifest_output: Option<PathBuf>,
    timestamp_utc: Option<String>,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{
        HypothesisRegistry, LockedExperimentDefinition, PartitionManifest, VolatileExecutionInfo,
    };
    use nullwake_voynich::run_m8d_ablation_experiment;

    fn map_err(err: nullwake_voynich::VoynichError) -> NullwakeError {
        NullwakeError::Validation(err.to_string())
    }
    fn resolve_case_root(case_dir: Option<PathBuf>) -> PathBuf {
        case_dir.unwrap_or_else(|| PathBuf::from("cases").join("CASE-002-VOYNICH"))
    }
    fn load_catalog_and_data_root(
        catalog_path: Option<PathBuf>,
        case_root: &Path,
    ) -> std::result::Result<(nullwake_voynich::VoynichCorpusCatalog, PathBuf), NullwakeError> {
        let cat_path = catalog_path.unwrap_or_else(|| case_root.join("corpus_catalog.json"));
        let catalog =
            nullwake_voynich::VoynichCorpusCatalog::load_json(&cat_path).map_err(map_err)?;
        let data_root = cat_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| case_root.to_path_buf());
        Ok((catalog, data_root))
    }

    let root = resolve_case_root(case_dir);
    let default_cat = root
        .join("research_corpus")
        .join("corpus_catalog_m8b_v1.json");
    let (catalog, data_root) =
        load_catalog_and_data_root(Some(catalog_path.unwrap_or(default_cat)), &root)?;
    let part = PartitionManifest::load_json(&partition)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exp = LockedExperimentDefinition::load_json(&spec)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let hypotheses = HypothesisRegistry::load_json(&hyp_path.unwrap_or_else(|| {
        root.join("hypotheses")
            .join("hypothesis_registry_m8d_v2.json")
    }))
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let executed_at_utc = timestamp_utc.unwrap_or_else(|| format!("unix:{now_secs}"));
    let git_commit = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let volatile = VolatileExecutionInfo {
        executed_at_utc,
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        host_label: std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .ok(),
        git_commit,
        tool_command: Some("nullwake voynich run-m8d-ablation".into()),
    };

    let (report, manifest) =
        run_m8d_ablation_experiment(&exp, &catalog, &hypotheses, &part, &data_root, volatile)
            .map_err(map_err)?;

    let default_dir = PathBuf::from("runs")
        .join("CASE-002-VOYNICH")
        .join("ablation");
    let report_path =
        output.unwrap_or_else(|| default_dir.join(format!("{}_report.json", exp.experiment_id)));
    let manifest_path = manifest_output.unwrap_or_else(|| {
        report_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!(
                "{}_reproducibility_manifest.json",
                exp.experiment_id
            ))
    });

    report.write_json(&report_path).map_err(map_err)?;
    manifest
        .write_json(&manifest_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!(
        "OK  experiment_id={} outcome={:?} m8c_exact={} report_digest={} manifest_deterministic_digest={} report={} manifest={}",
        report.experiment_id,
        report.outcome_classification,
        report.stage_a_m8c_reproduction.exact_bit_for_bit_match,
        report.report_digest.as_deref().unwrap_or("-"),
        manifest.deterministic_digest.as_deref().unwrap_or("-"),
        report_path.display(),
        manifest_path.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn verify_m8d_ablation_cmd(
    catalog_path: Option<PathBuf>,
    partition: PathBuf,
    spec: PathBuf,
    hyp_path: Option<PathBuf>,
    report: PathBuf,
    manifest: PathBuf,
    case_dir: Option<PathBuf>,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{
        ExperimentReproducibilityManifest, HypothesisRegistry, LockedExperimentDefinition,
        PartitionManifest,
    };
    use nullwake_voynich::{verify_m8d_ablation_bundle, M8dAblationReport};

    fn map_err(err: nullwake_voynich::VoynichError) -> NullwakeError {
        NullwakeError::Validation(err.to_string())
    }
    fn resolve_case_root(case_dir: Option<PathBuf>) -> PathBuf {
        case_dir.unwrap_or_else(|| PathBuf::from("cases").join("CASE-002-VOYNICH"))
    }
    fn load_catalog_and_data_root(
        catalog_path: Option<PathBuf>,
        case_root: &Path,
    ) -> std::result::Result<(nullwake_voynich::VoynichCorpusCatalog, PathBuf), NullwakeError> {
        let cat_path = catalog_path.unwrap_or_else(|| case_root.join("corpus_catalog.json"));
        let catalog =
            nullwake_voynich::VoynichCorpusCatalog::load_json(&cat_path).map_err(map_err)?;
        let data_root = cat_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| case_root.to_path_buf());
        Ok((catalog, data_root))
    }

    let root = resolve_case_root(case_dir);
    let default_cat = root
        .join("research_corpus")
        .join("corpus_catalog_m8b_v1.json");
    let (catalog, data_root) =
        load_catalog_and_data_root(Some(catalog_path.unwrap_or(default_cat)), &root)?;
    let part = PartitionManifest::load_json(&partition)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exp = LockedExperimentDefinition::load_json(&spec)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let hypotheses = HypothesisRegistry::load_json(&hyp_path.unwrap_or_else(|| {
        root.join("hypotheses")
            .join("hypothesis_registry_m8d_v2.json")
    }))
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let stored_report = M8dAblationReport::load_json(&report).map_err(map_err)?;
    let stored_manifest = ExperimentReproducibilityManifest::load_json(&manifest)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    verify_m8d_ablation_bundle(
        &exp,
        &catalog,
        &hypotheses,
        &part,
        &data_root,
        &stored_report,
        &stored_manifest,
    )
    .map_err(map_err)?;

    println!(
        "OK  verified=true experiment_id={} m8c_exact={} report_digest={} manifest_deterministic_digest={}",
        stored_report.experiment_id,
        stored_report.stage_a_m8c_reproduction.exact_bit_for_bit_match,
        stored_report.report_digest.as_deref().unwrap_or("-"),
        stored_manifest.deterministic_digest.as_deref().unwrap_or("-")
    );
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_arguments)]
fn run_m8d1_dose_response_cmd(
    catalog_path: Option<PathBuf>,
    partition: PathBuf,
    spec: PathBuf,
    hyp_path: Option<PathBuf>,
    case_dir: Option<PathBuf>,
    output: Option<PathBuf>,
    manifest_output: Option<PathBuf>,
    timestamp_utc: Option<String>,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{
        HypothesisRegistry, LockedExperimentDefinition, PartitionManifest, VolatileExecutionInfo,
    };
    use nullwake_voynich::{run_m8d1_dose_response_experiment, VoynichCorpusCatalog};

    let root = case_dir.unwrap_or_else(|| PathBuf::from("cases").join("CASE-002-VOYNICH"));
    let cat_path = catalog_path.unwrap_or_else(|| {
        root.join("research_corpus")
            .join("corpus_catalog_m8b_v1.json")
    });
    let catalog = VoynichCorpusCatalog::load_json(&cat_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let data_root = cat_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    let part = PartitionManifest::load_json(&partition)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exp = LockedExperimentDefinition::load_json(&spec)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let hypotheses = HypothesisRegistry::load_json(&hyp_path.unwrap_or_else(|| {
        root.join("hypotheses")
            .join("hypothesis_registry_m8d1_v3.json")
    }))
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let volatile = VolatileExecutionInfo {
        executed_at_utc: timestamp_utc.unwrap_or_else(|| format!("unix:{now_secs}")),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        host_label: std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .ok(),
        git_commit: None,
        tool_command: Some("nullwake voynich run-m8d1-dose-response".into()),
    };

    let (report, manifest) =
        run_m8d1_dose_response_experiment(&exp, &catalog, &hypotheses, &part, &data_root, volatile)
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    let default_dir = PathBuf::from("runs")
        .join("CASE-002-VOYNICH")
        .join("dose_response");
    let report_path =
        output.unwrap_or_else(|| default_dir.join(format!("{}_report.json", exp.experiment_id)));
    let manifest_path = manifest_output.unwrap_or_else(|| {
        report_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!(
                "{}_reproducibility_manifest.json",
                exp.experiment_id
            ))
    });

    report
        .write_json(&report_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    manifest
        .write_json(&manifest_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!(
        "OK  experiment_id={} selected={} outcome={:?} count={} report_digest={} manifest_deterministic_digest={} report={} manifest={}",
        report.experiment_id,
        report.selected_final_model_id,
        report.outcome_classification,
        report.preregistered_candidate_count,
        report.report_digest.as_deref().unwrap_or("-"),
        manifest.deterministic_digest.as_deref().unwrap_or("-"),
        report_path.display(),
        manifest_path.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn verify_m8d1_dose_response_cmd(
    catalog_path: Option<PathBuf>,
    partition: PathBuf,
    spec: PathBuf,
    hyp_path: Option<PathBuf>,
    report: PathBuf,
    manifest: PathBuf,
    case_dir: Option<PathBuf>,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{
        ExperimentReproducibilityManifest, HypothesisRegistry, LockedExperimentDefinition,
        PartitionManifest,
    };
    use nullwake_voynich::{
        verify_m8d1_dose_response_bundle, M8d1DoseResponseReport, VoynichCorpusCatalog,
    };

    let root = case_dir.unwrap_or_else(|| PathBuf::from("cases").join("CASE-002-VOYNICH"));
    let cat_path = catalog_path.unwrap_or_else(|| {
        root.join("research_corpus")
            .join("corpus_catalog_m8b_v1.json")
    });
    let catalog = VoynichCorpusCatalog::load_json(&cat_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let data_root = cat_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    let part = PartitionManifest::load_json(&partition)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exp = LockedExperimentDefinition::load_json(&spec)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let hypotheses = HypothesisRegistry::load_json(&hyp_path.unwrap_or_else(|| {
        root.join("hypotheses")
            .join("hypothesis_registry_m8d1_v3.json")
    }))
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let stored_report = M8d1DoseResponseReport::load_json(&report)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let stored_manifest = ExperimentReproducibilityManifest::load_json(&manifest)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    verify_m8d1_dose_response_bundle(
        &exp,
        &catalog,
        &hypotheses,
        &part,
        &data_root,
        &stored_report,
        &stored_manifest,
    )
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!(
        "OK  verified=true experiment_id={} selected={} report_digest={} manifest_deterministic_digest={}",
        stored_report.experiment_id,
        stored_report.selected_final_model_id,
        stored_report.report_digest.as_deref().unwrap_or("-"),
        stored_manifest.deterministic_digest.as_deref().unwrap_or("-")
    );
    Ok(ExitCode::SUCCESS)
}

fn check_m8e_corpus_cmd(
    catalog_path: PathBuf,
    partition_path: PathBuf,
    corpus_root: Option<PathBuf>,
    exposure_path: PathBuf,
    primary_witness: String,
    allow_synthetic_fixture: bool,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::PartitionManifest;
    use nullwake_voynich::{
        check_m8e_corpus_eligibility, EvidenceExposureInventory, VoynichCorpusCatalog,
    };

    let root = corpus_root.unwrap_or_else(|| {
        catalog_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    });
    let catalog = VoynichCorpusCatalog::load_json(&catalog_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let partition = PartitionManifest::load_json(&partition_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exposure = EvidenceExposureInventory::load_json(&exposure_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    let summary = check_m8e_corpus_eligibility(
        &catalog,
        &partition,
        &root,
        &exposure,
        &primary_witness,
        allow_synthetic_fixture,
    )
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(ExitCode::SUCCESS)
}

fn bind_m8e_spec_cmd(
    protocol_spec_path: PathBuf,
    catalog_path: PathBuf,
    partition_path: PathBuf,
    primary_witness: String,
    experiment_id: String,
    timestamp_utc: Option<String>,
    output: PathBuf,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{EvaluationMode, LockedExperimentDefinition, PartitionManifest};
    use nullwake_voynich::{bind_m8e_confirmatory_spec, VoynichCorpusCatalog};

    let protocol = LockedExperimentDefinition::load_json(&protocol_spec_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let catalog = VoynichCorpusCatalog::load_json(&catalog_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let partition = PartitionManifest::load_json(&partition_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ts = timestamp_utc.unwrap_or_else(|| format!("unix:{now_secs}"));

    let bound = bind_m8e_confirmatory_spec(
        &protocol,
        &catalog,
        &partition,
        &primary_witness,
        &experiment_id,
        EvaluationMode::ConfirmatoryHeldOut,
        &ts,
    )
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    bound
        .write_locked_no_overwrite(&output)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!(
        "OK  experiment_id={} mode={:?} lock_digest={} path={}",
        bound.experiment_id,
        bound.evaluation_mode,
        bound.lock_digest.as_deref().unwrap_or("-"),
        output.display()
    );
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_arguments)]
fn run_m8e_eval_cmd(
    package_path: PathBuf,
    exposure_path: PathBuf,
    spec_path: PathBuf,
    catalog_path: PathBuf,
    partition_path: PathBuf,
    corpus_root: Option<PathBuf>,
    primary_witness: String,
    allow_synthetic_fixture: bool,
    report_out: PathBuf,
    manifest_out: PathBuf,
    timestamp_utc: Option<String>,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{LockedExperimentDefinition, PartitionManifest, VolatileExecutionInfo};
    use nullwake_voynich::{
        run_m8e_independent_evaluation, EvidenceExposureInventory, FrozenModelPackage,
        VoynichCorpusCatalog,
    };

    let root = corpus_root.unwrap_or_else(|| {
        catalog_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    });
    let pkg = FrozenModelPackage::load_json(&package_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exposure = EvidenceExposureInventory::load_json(&exposure_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let spec = LockedExperimentDefinition::load_json(&spec_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let catalog = VoynichCorpusCatalog::load_json(&catalog_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let partition = PartitionManifest::load_json(&partition_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let executed_at_utc = timestamp_utc.unwrap_or_else(|| format!("unix:{now_secs}"));
    let git_commit = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let volatile = VolatileExecutionInfo {
        executed_at_utc,
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        host_label: std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .ok(),
        git_commit,
        tool_command: Some("nullwake voynich run-m8e-eval".into()),
    };

    let (report, manifest) = run_m8e_independent_evaluation(
        &pkg,
        &exposure,
        &spec,
        &catalog,
        &partition,
        &root,
        &primary_witness,
        allow_synthetic_fixture,
        volatile,
    )
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    report
        .write_json(&report_out)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    manifest
        .write_json(&manifest_out)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!(
        "OK  experiment_id={} mode={:?} outcome={:?} folios={} quires={} report_digest={} manifest_deterministic_digest={} report={} manifest={}",
        report.experiment_id,
        report.evaluation_mode,
        report.outcome_classification,
        report.eligibility.eligible_heldout_folios,
        report.eligibility.eligible_quires.len(),
        report.report_digest.as_deref().unwrap_or("-"),
        manifest.deterministic_digest.as_deref().unwrap_or("-"),
        report_out.display(),
        manifest_out.display()
    );
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_arguments)]
fn verify_m8e_eval_cmd(
    package_path: PathBuf,
    exposure_path: PathBuf,
    spec_path: PathBuf,
    catalog_path: PathBuf,
    partition_path: PathBuf,
    corpus_root: Option<PathBuf>,
    primary_witness: String,
    allow_synthetic_fixture: bool,
    report_path: PathBuf,
    manifest_path: PathBuf,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{
        ExperimentReproducibilityManifest, LockedExperimentDefinition, PartitionManifest,
    };
    use nullwake_voynich::{
        verify_m8e_evaluation_bundle, EvidenceExposureInventory, FrozenModelPackage,
        M8eEvaluationReport, VoynichCorpusCatalog,
    };

    let root = corpus_root.unwrap_or_else(|| {
        catalog_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    });
    let pkg = FrozenModelPackage::load_json(&package_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exposure = EvidenceExposureInventory::load_json(&exposure_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let spec = LockedExperimentDefinition::load_json(&spec_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let catalog = VoynichCorpusCatalog::load_json(&catalog_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let partition = PartitionManifest::load_json(&partition_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let stored_report = M8eEvaluationReport::load_json(&report_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let stored_manifest = ExperimentReproducibilityManifest::load_json(&manifest_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    verify_m8e_evaluation_bundle(
        &pkg,
        &exposure,
        &spec,
        &catalog,
        &partition,
        &root,
        &primary_witness,
        allow_synthetic_fixture,
        &stored_report,
        &stored_manifest,
    )
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!(
        "OK  verified=true experiment_id={} mode={:?} report_digest={} manifest_deterministic_digest={}",
        stored_report.experiment_id,
        stored_report.evaluation_mode,
        stored_report.report_digest.as_deref().unwrap_or("-"),
        stored_manifest.deterministic_digest.as_deref().unwrap_or("-")
    );
    Ok(ExitCode::SUCCESS)
}

fn build_m8e_package_cmd(
    research_dir: PathBuf,
    output: PathBuf,
    expected_package_digest: Option<String>,
    overwrite: bool,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::hash_bytes;
    use nullwake_voynich::FrozenModelPackage;

    if output.exists() && !overwrite {
        return Err(NullwakeError::Validation(format!(
            "refusing to overwrite existing file '{}' without --overwrite",
            output.display()
        )));
    }

    let pliny_path = research_dir.join("controls/pliny_nh20_latin_excerpt.txt");
    if !pliny_path.exists() {
        return Err(NullwakeError::Validation(format!(
            "missing external Pliny Book 20 control at '{}'; reconstruct it via `python scripts/reconstruct_pliny_control.py --fetch --out {}` (see DATA_PROVENANCE.md; expected SHA-256 8b77da9b09fca7e645ad74ec65fbd674c35dc996d2ca37b63f4310dc7ff61884)",
            pliny_path.display(),
            pliny_path.display()
        )));
    }

    let pkg = FrozenModelPackage::build_from_dev_corpus(&research_dir)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let digest = pkg
        .verify_all_digests()
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    if let Some(expected) = expected_package_digest {
        let exp = expected.trim().to_ascii_lowercase();
        if digest != exp {
            return Err(NullwakeError::Validation(format!(
                "reconstructed package_digest mismatch: expected={exp}, computed={digest}"
            )));
        }
    }

    pkg.write_json(&output)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let out_bytes = std::fs::read(&output).map_err(|e| {
        NullwakeError::Validation(format!(
            "failed to read written package '{}': {e}",
            output.display()
        ))
    })?;
    let file_sha = hash_bytes(&out_bytes);

    println!(
        "OK  package_id={} models={} package_digest={} file_sha256={} output={}",
        pkg.package_id,
        pkg.frozen_manifest.len(),
        digest,
        file_sha,
        output.display()
    );
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_arguments)]
fn run_m9b_naibbe_hybrid_cmd(
    catalog_path: Option<PathBuf>,
    partition: PathBuf,
    spec: PathBuf,
    hyp_path: Option<PathBuf>,
    case_dir: Option<PathBuf>,
    output: Option<PathBuf>,
    manifest_output: Option<PathBuf>,
    timestamp_utc: Option<String>,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{
        HypothesisRegistry, LockedExperimentDefinition, PartitionManifest, VolatileExecutionInfo,
    };
    use nullwake_voynich::{run_m9b_naibbe_hybrid_experiment, VoynichCorpusCatalog};

    let root = case_dir.unwrap_or_else(|| PathBuf::from("cases").join("CASE-002-VOYNICH"));
    let cat_path = catalog_path.unwrap_or_else(|| {
        root.join("research_corpus")
            .join("corpus_catalog_m8b_v1.json")
    });
    let catalog = VoynichCorpusCatalog::load_json(&cat_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let data_root = cat_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    let part = PartitionManifest::load_json(&partition)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exp = LockedExperimentDefinition::load_json(&spec)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let hypotheses = HypothesisRegistry::load_json(&hyp_path.unwrap_or_else(|| {
        root.join("hypotheses")
            .join("hypothesis_registry_m9b_v4.json")
    }))
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let volatile = VolatileExecutionInfo {
        executed_at_utc: timestamp_utc.unwrap_or_else(|| format!("unix:{now_secs}")),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        host_label: std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .ok(),
        git_commit: None,
        tool_command: Some("nullwake voynich run-m9b-naibbe-hybrid".into()),
    };

    let (report, manifest) =
        run_m9b_naibbe_hybrid_experiment(&exp, &catalog, &hypotheses, &part, &data_root, volatile)
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    let default_dir = PathBuf::from("runs")
        .join("CASE-002-VOYNICH")
        .join("naibbe_hybrid");
    let report_path =
        output.unwrap_or_else(|| default_dir.join(format!("{}_report.json", exp.experiment_id)));
    let manifest_path = manifest_output.unwrap_or_else(|| {
        report_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!(
                "{}_reproducibility_manifest.json",
                exp.experiment_id
            ))
    });

    report
        .write_json(&report_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    manifest
        .write_json(&manifest_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!(
        "OK  experiment_id={} outcome={:?} models={} report_digest={} manifest_deterministic_digest={} report={} manifest={}",
        report.experiment_id,
        report.outcome_classification,
        report.model_results.len(),
        report.report_digest.as_deref().unwrap_or("-"),
        manifest.deterministic_digest.as_deref().unwrap_or("-"),
        report_path.display(),
        manifest_path.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn verify_m9b_naibbe_hybrid_cmd(
    catalog_path: Option<PathBuf>,
    partition: PathBuf,
    spec: PathBuf,
    hyp_path: Option<PathBuf>,
    report: PathBuf,
    manifest: PathBuf,
    case_dir: Option<PathBuf>,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{
        ExperimentReproducibilityManifest, HypothesisRegistry, LockedExperimentDefinition,
        PartitionManifest,
    };
    use nullwake_voynich::{
        verify_m9b_naibbe_hybrid_bundle, M9bNaibbeHybridReport, VoynichCorpusCatalog,
    };

    let root = case_dir.unwrap_or_else(|| PathBuf::from("cases").join("CASE-002-VOYNICH"));
    let cat_path = catalog_path.unwrap_or_else(|| {
        root.join("research_corpus")
            .join("corpus_catalog_m8b_v1.json")
    });
    let catalog = VoynichCorpusCatalog::load_json(&cat_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let data_root = cat_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    let part = PartitionManifest::load_json(&partition)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exp = LockedExperimentDefinition::load_json(&spec)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let hypotheses = HypothesisRegistry::load_json(&hyp_path.unwrap_or_else(|| {
        root.join("hypotheses")
            .join("hypothesis_registry_m9b_v4.json")
    }))
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let stored_report = M9bNaibbeHybridReport::load_json(&report)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let stored_manifest = ExperimentReproducibilityManifest::load_json(&manifest)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    verify_m9b_naibbe_hybrid_bundle(
        &exp,
        &catalog,
        &hypotheses,
        &part,
        &data_root,
        &stored_report,
        &stored_manifest,
    )
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!(
        "OK  verified=true experiment_id={} models={} report_digest={} manifest_deterministic_digest={}",
        stored_report.experiment_id,
        stored_report.model_results.len(),
        stored_report.report_digest.as_deref().unwrap_or("-"),
        stored_manifest.deterministic_digest.as_deref().unwrap_or("-")
    );
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_arguments)]
fn run_m9a_chord_wheel_cmd(
    catalog_path: Option<PathBuf>,
    partition: PathBuf,
    spec: PathBuf,
    hyp_path: Option<PathBuf>,
    case_dir: Option<PathBuf>,
    output: Option<PathBuf>,
    manifest_output: Option<PathBuf>,
    timestamp_utc: Option<String>,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{
        HypothesisRegistry, LockedExperimentDefinition, PartitionManifest, VolatileExecutionInfo,
    };
    use nullwake_voynich::{run_m9a_chord_wheel_experiment, VoynichCorpusCatalog};

    let root = case_dir.unwrap_or_else(|| PathBuf::from("cases").join("CASE-002-VOYNICH"));
    let cat_path = catalog_path.unwrap_or_else(|| {
        root.join("research_corpus")
            .join("corpus_catalog_m8b_v1.json")
    });
    let catalog = VoynichCorpusCatalog::load_json(&cat_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let data_root = cat_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    let part = PartitionManifest::load_json(&partition)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exp = LockedExperimentDefinition::load_json(&spec)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let hypotheses = HypothesisRegistry::load_json(&hyp_path.unwrap_or_else(|| {
        root.join("hypotheses")
            .join("hypothesis_registry_m9a_v5.json")
    }))
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let volatile = VolatileExecutionInfo {
        executed_at_utc: timestamp_utc.unwrap_or_else(|| format!("unix:{now_secs}")),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        host_label: std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .ok(),
        git_commit: None,
        tool_command: Some("nullwake voynich run-m9a-chord-wheel".into()),
    };

    let (report, manifest) =
        run_m9a_chord_wheel_experiment(&exp, &catalog, &hypotheses, &part, &data_root, volatile)
            .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    let default_dir = PathBuf::from("runs")
        .join("CASE-002-VOYNICH")
        .join("chord_wheel");
    let report_path =
        output.unwrap_or_else(|| default_dir.join(format!("{}_report.json", exp.experiment_id)));
    let manifest_path = manifest_output.unwrap_or_else(|| {
        report_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!(
                "{}_reproducibility_manifest.json",
                exp.experiment_id
            ))
    });

    report
        .write_json(&report_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    manifest
        .write_json(&manifest_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!(
        "OK  experiment_id={} outcome={:?} enumerated={} finalist={} best_t2={} best_t1={} report_digest={} manifest_deterministic_digest={} report={} manifest={}",
        report.experiment_id,
        report.outcome_classification,
        report.enumerated_count,
        report.selected_tier3_finalist_id,
        report.best_tier2_id,
        report.best_tier1_id,
        report.report_digest.as_deref().unwrap_or("-"),
        manifest.deterministic_digest.as_deref().unwrap_or("-"),
        report_path.display(),
        manifest_path.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn verify_m9a_chord_wheel_cmd(
    catalog_path: Option<PathBuf>,
    partition: PathBuf,
    spec: PathBuf,
    hyp_path: Option<PathBuf>,
    report: PathBuf,
    manifest: PathBuf,
    case_dir: Option<PathBuf>,
) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{
        ExperimentReproducibilityManifest, HypothesisRegistry, LockedExperimentDefinition,
        PartitionManifest,
    };
    use nullwake_voynich::{
        verify_m9a_chord_wheel_bundle, M9aChordWheelReport, VoynichCorpusCatalog,
    };

    let root = case_dir.unwrap_or_else(|| PathBuf::from("cases").join("CASE-002-VOYNICH"));
    let cat_path = catalog_path.unwrap_or_else(|| {
        root.join("research_corpus")
            .join("corpus_catalog_m8b_v1.json")
    });
    let catalog = VoynichCorpusCatalog::load_json(&cat_path)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let data_root = cat_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    let part = PartitionManifest::load_json(&partition)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let exp = LockedExperimentDefinition::load_json(&spec)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let hypotheses = HypothesisRegistry::load_json(&hyp_path.unwrap_or_else(|| {
        root.join("hypotheses")
            .join("hypothesis_registry_m9a_v5.json")
    }))
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let stored_report = M9aChordWheelReport::load_json(&report)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;
    let stored_manifest = ExperimentReproducibilityManifest::load_json(&manifest)
        .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    verify_m9a_chord_wheel_bundle(
        &exp,
        &catalog,
        &hypotheses,
        &part,
        &data_root,
        &stored_report,
        &stored_manifest,
    )
    .map_err(|e| NullwakeError::Validation(e.to_string()))?;

    println!(
        "OK  verified=true experiment_id={} enumerated={} finalist={} best_t2={} best_t1={} report_digest={} manifest_deterministic_digest={}",
        stored_report.experiment_id,
        stored_report.enumerated_count,
        stored_report.selected_tier3_finalist_id,
        stored_report.best_tier2_id,
        stored_report.best_tier1_id,
        stored_report.report_digest.as_deref().unwrap_or("-"),
        stored_manifest.deterministic_digest.as_deref().unwrap_or("-")
    );
    Ok(ExitCode::SUCCESS)
}

fn run_case(command: CaseCommands) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_research::{CaseManifest, CaseRegistry};

    fn map_err(err: nullwake_research::ResearchError) -> NullwakeError {
        NullwakeError::Validation(err.to_string())
    }

    fn build_case_registry(cases_dir: &Path) -> std::result::Result<CaseRegistry, NullwakeError> {
        let reg = if cases_dir.exists() {
            CaseRegistry::discover_from_cases_dir(cases_dir).map_err(map_err)?
        } else {
            CaseRegistry::new()
        };

        Ok(reg)
    }

    match command {
        CaseCommands::List { cases_dir } => {
            let root = cases_dir.unwrap_or_else(|| PathBuf::from("cases"));
            let reg = build_case_registry(&root)?;
            for m in reg.list() {
                let domain = serde_json::to_value(m.domain)
                    .ok()
                    .and_then(|v| v.as_str().map(|s| s.to_string()))
                    .unwrap_or_else(|| format!("{:?}", m.domain));
                let status = serde_json::to_value(m.status)
                    .ok()
                    .and_then(|v| v.as_str().map(|s| s.to_string()))
                    .unwrap_or_else(|| format!("{:?}", m.status));
                println!("{}\t{}\t{}\t{}", m.case_id, domain, status, m.title);
            }
            Ok(ExitCode::SUCCESS)
        }
        CaseCommands::Inspect {
            case,
            manifest,
            cases_dir,
        } => {
            let loaded = match (case, manifest) {
                (None, Some(path)) => CaseManifest::load_json(&path).map_err(map_err)?,
                (Some(case_id), None) => {
                    let root = cases_dir.unwrap_or_else(|| PathBuf::from("cases"));
                    let reg = build_case_registry(&root)?;
                    reg.get(&case_id).cloned().ok_or_else(|| {
                        NullwakeError::Validation(format!("unknown case '{case_id}'"))
                    })?
                }
                (Some(_), Some(_)) => {
                    return Err(NullwakeError::Validation(
                        "specify either --case or --manifest, not both".into(),
                    ));
                }
                (None, None) => {
                    return Err(NullwakeError::Validation(
                        "specify --case <CASE_ID> or --manifest <PATH>".into(),
                    ));
                }
            };
            println!("{}", serde_json::to_string_pretty(&loaded)?);
            Ok(ExitCode::SUCCESS)
        }
        CaseCommands::Validate { manifest } => {
            let loaded = CaseManifest::load_json(&manifest).map_err(map_err)?;
            let digest = match loaded.manifest_digest {
                Some(_) => loaded.verify_embedded_digest().map_err(map_err)?,
                None => loaded.compute_digest().map_err(map_err)?,
            };
            println!(
                "OK  case_id={} schema={} digest={} embedded_digest={}",
                loaded.case_id,
                loaded.schema_version,
                digest,
                loaded.manifest_digest.is_some()
            );
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn run_ingest(command: IngestCommands) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_sim::evidence::ingest::{
        apply_review_transition, case_syn_ingest_001, import_local_bytes, validate_ingest_catalog,
        AcquisitionRecord, ArtifactKindHint, ArtifactStore, IngestCatalog, IngestCatalogManifest,
        IngestEntityRef, ReviewState, ACQUISITION_SCHEMA_VERSION,
    };

    fn parse_review_state(s: &str) -> Result<ReviewState, NullwakeError> {
        Ok(match s {
            "acquired" => ReviewState::Acquired,
            "awaiting_source_identification" => ReviewState::AwaitingSourceIdentification,
            "awaiting_transcription" => ReviewState::AwaitingTranscription,
            "transcription_pending_review" => ReviewState::TranscriptionPendingReview,
            "translation_pending_review" => ReviewState::TranslationPendingReview,
            "claim_pending_review" => ReviewState::ClaimPendingReview,
            "reviewed_with_limitations" => ReviewState::ReviewedWithLimitations,
            "reviewed" => ReviewState::Reviewed,
            "rejected" => ReviewState::Rejected,
            "superseded" => ReviewState::Superseded,
            other => {
                return Err(NullwakeError::Validation(format!(
                    "unknown review state '{other}'"
                )))
            }
        })
    }

    match command {
        IngestCommands::ValidateFixtures { store, output } => {
            let cat = case_syn_ingest_001(&store)?;
            let report = validate_ingest_catalog(&cat)?;
            println!(
                "ingest_fixture ok={} artifacts={} claims={} pending={}",
                report.ok,
                cat.artifacts.len(),
                cat.candidate_claims.len(),
                report.pending_human_review_count
            );
            for e in &report.errors {
                eprintln!("error: {e}");
            }
            if let Some(out) = output {
                fs::create_dir_all(&out)?;
                cat.write_json(&out.join("ingest_catalog.json"))?;
                let man = IngestCatalogManifest::from_catalog(&cat)?;
                fs::write(
                    out.join("ingest_manifest.json"),
                    serde_json::to_vec_pretty(&man)?,
                )?;
                println!("wrote {}", out.display());
            }
            Ok(if report.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        IngestCommands::ImportArtifact {
            store,
            file,
            acquisition_id,
            catalog,
            url,
            content_type,
        } => {
            let bytes = fs::read(&file)?;
            let mut art_store = ArtifactStore::open(&store)?;
            let mut cat = if catalog.exists() {
                IngestCatalog::load_json(&catalog)?
            } else {
                IngestCatalog::new("INGEST-CLI")
            };
            cat.artifact_store_root = Some(store.display().to_string());
            let filename = file
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string());
            let (art, acq) = import_local_bytes(
                &mut art_store,
                &bytes,
                AcquisitionRecord {
                    schema_version: ACQUISITION_SCHEMA_VERSION.into(),
                    acquisition_id,
                    artifact_id: String::new(),
                    requested_url: url.clone(),
                    resolved_url: url,
                    redirect_chain: vec![],
                    http_status: None,
                    content_type: content_type.clone(),
                    content_length: None,
                    acquired_filename: filename.clone(),
                    retrieval_timestamp_utc: {
                        let secs = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs();
                        format!("{secs}")
                    },
                    retrieval_method: "local_import".into(),
                    tool_version: Some(env!("CARGO_PKG_VERSION").into()),
                    host_or_custodian: None,
                    archive_collection_id: None,
                    document_title: None,
                    claimed_original_creator: None,
                    claimed_creation_date: None,
                    publication_or_reproduction_date: None,
                    access_status: Some("local_import".into()),
                    rights_or_license: None,
                    artifact_kind_hint: ArtifactKindHint::UnknownReproduction,
                    retrieval_notes: vec!["CLI local_import".into()],
                    parent_source_refs: vec![],
                    digest: None,
                },
                content_type,
                filename,
            )?;
            cat.insert_artifact(art.clone())?;
            cat.insert_acquisition(acq.clone())?;
            let cat = cat.with_digest()?;
            if let Some(parent) = catalog.parent() {
                fs::create_dir_all(parent)?;
            }
            cat.write_json(&catalog)?;
            println!(
                "imported artifact_id={} sha256={} acquisition_id={} catalog_digest={}",
                art.artifact_id,
                art.sha256,
                acq.acquisition_id,
                cat.catalog_digest.as_deref().unwrap_or("")
            );
            Ok(ExitCode::SUCCESS)
        }
        IngestCommands::VerifyArtifact {
            store,
            artifact_id,
            catalog,
        } => {
            let cat = IngestCatalog::load_json(&catalog)?;
            let mut art_store = ArtifactStore::open(&store)?;
            for a in cat.artifacts.values() {
                art_store.insert_index(a.clone())?;
            }
            let ok = art_store.verify_digest(&artifact_id)?;
            println!("artifact_id={artifact_id} digest_ok={ok}");
            Ok(if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        IngestCommands::InspectAcquisition { catalog, id } => {
            let cat = IngestCatalog::load_json(&catalog)?;
            let acq = cat
                .acquisitions
                .get(&id)
                .ok_or_else(|| NullwakeError::Validation(format!("unknown acquisition '{id}'")))?;
            println!("{}", serde_json::to_string_pretty(acq)?);
            Ok(ExitCode::SUCCESS)
        }
        IngestCommands::TraceLineage { catalog, kind, id } => {
            let cat = IngestCatalog::load_json(&catalog)?;
            let target = match kind.as_str() {
                "artifact" => IngestEntityRef::Artifact { id: id.clone() },
                "acquisition" => IngestEntityRef::Acquisition { id: id.clone() },
                "transcription" => IngestEntityRef::Transcription { id: id.clone() },
                "translation" => IngestEntityRef::Translation { id: id.clone() },
                "candidate_claim" => IngestEntityRef::CandidateClaim { id: id.clone() },
                other => return Err(NullwakeError::Validation(format!("unknown kind '{other}'"))),
            };
            for e in &cat.edges {
                if e.from == target || e.to == target {
                    println!(
                        "{:?} --{:?}--> {:?} {}",
                        e.from,
                        e.relation,
                        e.to,
                        e.notes.as_deref().unwrap_or("")
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        IngestCommands::InspectLocator { catalog, id } => {
            let cat = IngestCatalog::load_json(&catalog)?;
            let loc = cat
                .locators
                .get(&id)
                .ok_or_else(|| NullwakeError::Validation(format!("unknown locator '{id}'")))?;
            println!("{}", serde_json::to_string_pretty(loc)?);
            Ok(ExitCode::SUCCESS)
        }
        IngestCommands::ReviewQueue {
            catalog,
            historical_active,
        } => {
            use nullwake_sim::evidence::ingest::active_historical_pending_claims;
            let cat = IngestCatalog::load_json(&catalog)?;
            if historical_active {
                let ids = active_historical_pending_claims(&cat);
                println!("active_historical_pending_count={}", ids.len());
                for id in &ids {
                    let c = &cat.candidate_claims[id];
                    println!(
                        "{} status={:?} method={:?} locator={} transcription={} revises={}",
                        c.claim_id,
                        c.review_status,
                        c.extraction_method,
                        c.locator_id,
                        c.transcription_id.as_deref().unwrap_or("-"),
                        c.revises.as_deref().unwrap_or("-")
                    );
                }
            } else {
                for c in cat.candidate_claims.values() {
                    if matches!(c.review_status, ReviewState::ClaimPendingReview) {
                        println!(
                            "{} status={:?} method={:?} locator={}",
                            c.claim_id, c.review_status, c.extraction_method, c.locator_id
                        );
                    }
                }
                for t in cat.transcriptions.values() {
                    if matches!(t.review_status, ReviewState::TranscriptionPendingReview) {
                        println!(
                            "transcription {} status={:?}",
                            t.transcription_id, t.review_status
                        );
                    }
                }
                for t in cat.translations.values() {
                    if matches!(t.review_status, ReviewState::TranslationPendingReview) {
                        println!(
                            "translation {} status={:?}",
                            t.translation_id, t.review_status
                        );
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        IngestCommands::RecordReview {
            catalog,
            subject_kind,
            subject_id,
            from,
            to,
            reason,
            actor,
            human,
            event_id,
            output,
        } => {
            let mut cat = IngestCatalog::load_json(&catalog)?;
            // Recover projections if a prior append left status out of sync.
            let reconciled = cat.reconcile_candidate_claim_review_projections()?;
            for id in &reconciled {
                eprintln!("reconciled_review_projection claim={id}");
            }
            let from_s = parse_review_state(&from)?;
            let to_s = parse_review_state(&to)?;
            let ev = apply_review_transition(
                from_s,
                to_s,
                subject_kind.clone(),
                subject_id.clone(),
                reason,
                Some(actor),
                human,
                None,
                event_id,
            )?;
            let applied = if subject_kind == "candidate_claim" {
                cat.apply_candidate_claim_review(ev)?
            } else {
                cat.push_review_event(ev.clone())?;
                ev
            };
            println!("{}", serde_json::to_string_pretty(&applied)?);
            if subject_kind == "candidate_claim" {
                if let Some(claim) = cat.candidate_claims.get(&subject_id) {
                    println!(
                        "claim_status_after={:?} extraction_method={:?}",
                        claim.review_status, claim.extraction_method
                    );
                }
            }
            let cat = cat.with_digest()?;
            let out = output.unwrap_or(catalog);
            cat.write_json(&out)?;
            Ok(ExitCode::SUCCESS)
        }
        IngestCommands::Validate { catalog } => {
            let cat = IngestCatalog::load_json(&catalog)?;
            let report = validate_ingest_catalog(&cat)?;
            println!(
                "ok={} pending_human_review={} errors={} warnings={}",
                report.ok,
                report.pending_human_review_count,
                report.errors.len(),
                report.warnings.len()
            );
            for e in &report.errors {
                eprintln!("error: {e}");
            }
            Ok(if report.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        IngestCommands::Rebuild { catalog } => {
            let cat = IngestCatalog::load_json(&catalog)?;
            let d = cat.offline_rebuild_digest()?;
            println!("catalog_id={} offline_digest={d}", cat.catalog_id);
            if let Some(stored) = &cat.catalog_digest {
                println!("stored_digest={stored} match={}", stored == &d);
            }
            Ok(ExitCode::SUCCESS)
        }
        IngestCommands::VerifyManifest { catalog, manifest } => {
            let cat = IngestCatalog::load_json(&catalog)?;
            let man: IngestCatalogManifest = serde_json::from_slice(&fs::read(&manifest)?)?;
            let ok = cat.verify_manifest(&man)?;
            println!("manifest_ok={ok}");
            println!("{}", man.integrity_note);
            Ok(if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        IngestCommands::ExportReport { catalog } => {
            let cat = IngestCatalog::load_json(&catalog)?;
            let report = validate_ingest_catalog(&cat)?;
            println!("# Ingest report: {}", cat.catalog_id);
            if let Some(t) = &cat.title {
                println!("title: {t}");
            }
            println!(
                "digest: {}",
                cat.catalog_digest.as_deref().unwrap_or("unset")
            );
            println!("artifacts: {}", cat.artifacts.len());
            println!("acquisitions: {}", cat.acquisitions.len());
            println!("acquisition_failures: {}", cat.acquisition_failures.len());
            println!("transcriptions: {}", cat.transcriptions.len());
            println!("translations: {}", cat.translations.len());
            println!("candidate_claims: {}", cat.candidate_claims.len());
            println!(
                "pending_human_review: {}",
                report.pending_human_review_count
            );
            println!("provenance_edges: {}", cat.edges.len());
            println!("review_events: {}", cat.review_events.len());
            for f in &cat.acquisition_failures {
                println!("failure {} — {}", f.acquisition_id, f.failure_reason);
            }
            for c in cat.candidate_claims.values() {
                println!(
                    "claim {} status={:?} locator={} span={:?}",
                    c.claim_id,
                    c.review_status,
                    c.locator_id,
                    c.original_language_span.as_deref().map(|s| {
                        let count = s.chars().count();
                        if count > 80 {
                            format!("{}…", s.chars().take(80).collect::<String>())
                        } else {
                            s.to_string()
                        }
                    })
                );
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn run_hypothesis(command: HypothesisCommands) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_sim::hypothesis::{
        case_syn_001_h_evidence, case_syn_001_hypotheses, find_discriminating_observables,
        validate_hypothesis_catalog, HypothesisCatalog, HypothesisCatalogManifest,
        InvestigationFixture,
    };

    match command {
        HypothesisCommands::ValidateFixtures => {
            let hyp = case_syn_001_hypotheses()?;
            let ev = case_syn_001_h_evidence()?;
            let report = validate_hypothesis_catalog(&hyp)?;
            println!(
                "hypothesis_catalog ok={} hypotheses={} prediction_sets={}",
                report.ok, report.hypothesis_count, report.prediction_set_count
            );
            for e in &report.errors {
                eprintln!("error: {e}");
            }
            for w in &report.warnings {
                eprintln!("warning: {w}");
            }
            println!(
                "evidence_catalog id={} evidence={}",
                ev.catalog_id,
                ev.evidence.len()
            );
            let inv = InvestigationFixture::build()?;
            inv.assert_sim_outcomes()?;
            println!("H1/H2 sim outcomes match declared mechanisms");
            if report.ok {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::FAILURE)
            }
        }
        HypothesisCommands::Inspect { catalog } => {
            let hyp = match catalog {
                Some(p) => HypothesisCatalog::load_json(&p)?,
                None => case_syn_001_hypotheses()?,
            };
            for (id, h) in &hyp.hypotheses {
                println!(
                    "{id}\t{:?}\t{}\tassumptions={}",
                    h.status,
                    h.claimed_mechanism,
                    h.assumptions.required_assumptions.len()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        HypothesisCommands::InspectPredictions { set } => {
            let hyp = case_syn_001_hypotheses()?;
            let ps = hyp.prediction_sets.get(&set).ok_or_else(|| {
                NullwakeError::Validation(format!("unknown prediction set '{set}'"))
            })?;
            println!(
                "set={} version={} locked={} kind={:?} digest={}",
                ps.prediction_set_id,
                ps.version,
                ps.locked,
                ps.lock_kind,
                ps.digest.as_deref().unwrap_or("-")
            );
            println!("trust: {}", ps.trust_limitation);
            for (id, p) in &ps.predictions {
                println!(
                    "  {id}\t{:?}\t{:?}\t{}",
                    p.observable, p.lock_kind, p.generation_method
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        HypothesisCommands::CompareDemo { output } => {
            let inv = InvestigationFixture::build()?;
            let shared = inv.compare_shared_empty()?;
            let disc = inv.compare_with_acquisition()?;
            println!(
                "shared: compatible_descriptive={} incompatible_descriptive={} winner=none",
                shared.compatible_count_descriptive, shared.incompatible_count_descriptive
            );
            println!(
                "with_acq: compatible_descriptive={} incompatible_descriptive={} digest={}",
                disc.compatible_count_descriptive,
                disc.incompatible_count_descriptive,
                disc.digest.as_deref().unwrap_or("-")
            );
            for c in &disc.comparisons {
                if c.prediction_id.contains("alloc") {
                    println!(
                        "  {} -> {:?} ({})",
                        c.prediction_id, c.result, c.explanation
                    );
                }
            }
            if let Some(dir) = output {
                fs::create_dir_all(&dir)?;
                let path = dir.join("comparison_report.json");
                fs::write(&path, serde_json::to_vec_pretty(&disc)?)?;
                println!("wrote {}", path.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        HypothesisCommands::Discriminating => {
            let hyp = case_syn_001_hypotheses()?;
            let a = &hyp.prediction_sets["PS-H1-v1"];
            let b = &hyp.prediction_sets["PS-H2-v1"];
            let d = find_discriminating_observables(
                "H1-acquired-before-arrival",
                a,
                "H2-initially-empty",
                b,
                None,
                &[],
            );
            for c in d {
                println!(
                    "{:?}\t{}\t{}\t{:?}",
                    c.observable, c.prediction_a_summary, c.prediction_b_summary, c.status
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        HypothesisCommands::Assumptions => {
            let hyp = case_syn_001_hypotheses()?;
            for (id, h) in &hyp.hypotheses {
                println!("[{id}]");
                for a in &h.assumptions.required_assumptions {
                    println!("  required: {a}");
                }
                for a in &h.assumptions.fixed_before_evaluation {
                    println!("  fixed: {a}");
                }
                for a in &h.assumptions.adjustable_parameters {
                    println!("  adjustable: {a}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        HypothesisCommands::Verify { catalog } => {
            let hyp = match catalog {
                Some(p) => HypothesisCatalog::load_json(&p)?,
                None => case_syn_001_hypotheses()?,
            };
            let manifest = HypothesisCatalogManifest::from_catalog(&hyp)?;
            let ok = hyp.verify_manifest(&manifest)?;
            println!(
                "ok={ok} digest={} note={}",
                manifest.catalog_digest, manifest.integrity_note
            );
            if ok {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::FAILURE)
            }
        }
        HypothesisCommands::WriteFixture { output } => {
            fs::create_dir_all(&output)?;
            let hyp = case_syn_001_hypotheses()?;
            let ev = case_syn_001_h_evidence()?;
            hyp.write_json(&output.join("hypothesis_catalog.json"))?;
            ev.write_json(&output.join("evidence_catalog.json"))?;
            let inv = InvestigationFixture::build()?;
            let report = inv.compare_with_acquisition()?;
            fs::write(
                output.join("comparison_report.json"),
                serde_json::to_vec_pretty(&report)?,
            )?;
            println!("wrote fixtures under {}", output.display());
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn run_ensemble(command: EnsembleCommands) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_sim::ensemble::{
        analyze_sensitivity, build_report, case_syn_001_ensemble_bindings,
        case_syn_001_ensemble_uncertainty, default_parameter_registry, execute_ensemble,
        m6c_base_config, validate_ensemble_spec, EnsembleSpec, ExecutionMode, ParameterValue,
        ScenarioDesign, RNG_ALGORITHM_VERSION, SCENARIO_SCHEMA_VERSION,
    };
    use std::collections::BTreeMap;

    match command {
        EnsembleCommands::ListTargets => {
            let reg = default_parameter_registry();
            for t in reg.targets.values() {
                println!(
                    "{}\t{:?}\t{}",
                    t.target_id.as_str(),
                    t.units.kind,
                    t.description
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        EnsembleCommands::ValidateFixtures => {
            let unc = case_syn_001_ensemble_uncertainty()?;
            let bindings = case_syn_001_ensemble_bindings(&unc)?;
            let base = m6c_base_config()?;
            let spec = EnsembleSpec {
                schema_version: SCENARIO_SCHEMA_VERSION.into(),
                ensemble_id: "cli-validate".into(),
                experimental_question: "fixture validation".into(),
                base_config_id: "m4d-factor-b".into(),
                uncertainty_catalog_digest: unc.compute_digest()?,
                binding_registry_digest: bindings.compute_digest()?,
                design: ScenarioDesign::DeterministicSet {
                    assignments: vec![],
                },
                binding_ids: bindings.bindings.keys().cloned().collect(),
                binding_group_ids: bindings.groups.keys().cloned().collect(),
                execution_mode: ExecutionMode::CollectErrors,
                evidence_catalog_ref: Some("CASE-SYN-001".into()),
                evidence_catalog_digest: None,
            };
            let report = validate_ensemble_spec(&spec, &base, &bindings, &unc)?;
            if report.ok {
                println!(
                    "OK  unc={} bindings={}",
                    unc.compute_digest()?,
                    bindings.compute_digest()?
                );
                Ok(ExitCode::SUCCESS)
            } else {
                for i in &report.issues {
                    eprintln!("ISSUE  {i}");
                }
                Ok(ExitCode::FAILURE)
            }
        }
        EnsembleCommands::RunDemoSweep { levels, output } => {
            let unc = case_syn_001_ensemble_uncertainty()?;
            let bindings = case_syn_001_ensemble_bindings(&unc)?;
            let base = m6c_base_config()?;
            let n = levels.max(1);
            let vals: Vec<_> = (0..n)
                .map(|i| ParameterValue::Real(0.85 + (i as f64) * (0.3 / n.max(1) as f64)))
                .collect();
            let design = ScenarioDesign::BoundedSweep {
                levels: BTreeMap::from([("BIND-SPEED-BOUNDED".into(), vals.clone())]),
            };
            let spec = EnsembleSpec {
                schema_version: SCENARIO_SCHEMA_VERSION.into(),
                ensemble_id: "cli-demo-sweep".into(),
                experimental_question: "CLI demo speed sweep (unweighted)".into(),
                base_config_id: "m4d-factor-b".into(),
                uncertainty_catalog_digest: unc.compute_digest()?,
                binding_registry_digest: bindings.compute_digest()?,
                design,
                binding_ids: vec!["BIND-SPEED-BOUNDED".into()],
                binding_group_ids: vec![],
                execution_mode: ExecutionMode::CollectErrors,
                evidence_catalog_ref: None,
                evidence_catalog_digest: None,
            };
            let run = execute_ensemble(&spec, &base, &bindings, &unc)?;
            let pairs: Vec<(String, f64)> = vals
                .iter()
                .filter_map(|v| v.as_f64().ok().map(|x| ("speed".into(), x)))
                .collect();
            let sens = analyze_sensitivity(&run.records, &pairs)?;
            let report = build_report(
                &spec,
                run,
                Some(sens),
                vec!["CLI demo; not historical.".into()],
            )?;
            println!("{}", report.human_summary());
            if let Some(dir) = output {
                fs::create_dir_all(&dir)?;
                let path = dir.join("ensemble_report.json");
                fs::write(&path, serde_json::to_string_pretty(&report)?)?;
                println!("wrote {}", path.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        EnsembleCommands::SamplingInfo => {
            println!("rng_algorithm_version={RNG_ALGORITHM_VERSION}");
            println!(
                "contract=domain-separated ChaCha8; open unit via IEEE (1,2)-1 with LSB forced; not cryptographic"
            );
            println!("v1_defect=(k+0.5)/2^53 can equal 1.0 at k_max; do not use chacha8-domain-v1");
            println!("grids_are_not_probability_samples=true");
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn run_uncertainty(command: UncertaintyCommands) -> std::result::Result<ExitCode, NullwakeError> {
    use nullwake_sim::uncertainty::catalog::UncertaintyCatalogManifest;
    use nullwake_sim::uncertainty::validation::validate_or_err;
    use nullwake_sim::uncertainty::UncertaintyCatalog;

    match command {
        UncertaintyCommands::Validate { catalog } => {
            let cat = UncertaintyCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            println!(
                "OK  catalog_id={} digest={}",
                cat.catalog_id,
                cat.compute_digest()?
            );
            Ok(ExitCode::SUCCESS)
        }
        UncertaintyCommands::ListModels { catalog } => {
            let cat = UncertaintyCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            for m in cat.models.values() {
                println!(
                    "{}\t{}\t{:?}\thyp={}",
                    m.model_id, m.quantity_id, m.uncertainty_kind, m.hypothetical
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        UncertaintyCommands::Digest { catalog, report } => {
            let cat = UncertaintyCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            let man = UncertaintyCatalogManifest::from_catalog(&cat)?;
            println!("{}", serde_json::to_string_pretty(&man)?);
            if report {
                println!("{}", cat.report()?);
            }
            Ok(ExitCode::SUCCESS)
        }
        UncertaintyCommands::Verify { catalog, manifest } => {
            let cat = UncertaintyCatalog::read_json(&catalog)?;
            let text = fs::read_to_string(&manifest)?;
            let trusted: UncertaintyCatalogManifest = serde_json::from_str(&text)?;
            cat.verify_manifest(&trusted)?;
            println!("OK  uncertainty catalog verified against trusted manifest");
            Ok(ExitCode::SUCCESS)
        }
        UncertaintyCommands::WriteFixture { output } => {
            let cat = nullwake_sim::uncertainty::case_syn_001_uncertainty()?;
            if let Some(parent) = output.parent() {
                fs::create_dir_all(parent)?;
            }
            cat.write_json(&output)?;
            let man = UncertaintyCatalogManifest::from_catalog(&cat)?;
            let man_path = output.with_extension("manifest.json");
            fs::write(&man_path, serde_json::to_string_pretty(&man)?)?;
            println!(
                "wrote fixture {} digest={}",
                output.display(),
                man.catalog_digest
            );
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn run_evidence(command: EvidenceCommands) -> std::result::Result<ExitCode, NullwakeError> {
    match command {
        EvidenceCommands::Validate { catalog } => {
            let cat = EvidenceCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            let digest = cat.compute_digest()?;
            println!(
                "OK  catalog_id={} schema={} digest={}",
                cat.catalog_id, cat.schema_version, digest
            );
            Ok(ExitCode::SUCCESS)
        }
        EvidenceCommands::ListSources { catalog } => {
            let cat = EvidenceCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            for s in cat.list_sources() {
                println!("{}\t{}\t{}", s.source_id, format_category(s), s.title);
            }
            Ok(ExitCode::SUCCESS)
        }
        EvidenceCommands::ListEvidence { catalog } => {
            let cat = EvidenceCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            for e in cat.list_evidence() {
                println!(
                    "{}\t{:?}\t{:?}",
                    e.evidence_id, e.record_type, e.epistemic_class
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        EvidenceCommands::InspectClaim { catalog, claim } => {
            let cat = EvidenceCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            let c = cat
                .get_claim(&claim)
                .ok_or_else(|| NullwakeError::Validation(format!("claim '{claim}' not found")))?;
            println!("{}", serde_json::to_string_pretty(c)?);
            Ok(ExitCode::SUCCESS)
        }
        EvidenceCommands::TraceProvenance { catalog, kind, id } => {
            let cat = EvidenceCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            let start = parse_entity(&kind, &id)?;
            let trace = cat.trace_provenance(&start);
            println!("start\t{kind}\t{id}");
            for (rel, ent) in trace {
                println!("{:?}\t{:?}", rel, ent);
            }
            Ok(ExitCode::SUCCESS)
        }
        EvidenceCommands::FindClaims {
            catalog,
            subject,
            claim_type,
        } => {
            let cat = EvidenceCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            for c in cat.find_claims(subject.as_deref(), claim_type.as_deref()) {
                println!(
                    "{}\t{}\t{:?}\t{:?}",
                    c.claim_id, c.subject, c.claim_type, c.status
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        EvidenceCommands::Conflicts { catalog } => {
            let cat = EvidenceCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            let conflicts = cat.report_conflicts();
            println!("{}", serde_json::to_string_pretty(&conflicts)?);
            Ok(ExitCode::SUCCESS)
        }
        EvidenceCommands::Unknowns { catalog } => {
            let cat = EvidenceCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            for (entity, field, kind) in cat.report_unknown_fields() {
                if kind != PresenceKind::Known {
                    println!("{entity}\t{field}\t{kind:?}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        EvidenceCommands::Verify { catalog, manifest } => {
            let cat = EvidenceCatalog::read_json(&catalog)?;
            let text = fs::read_to_string(&manifest)?;
            let trusted: EvidenceCatalogManifest = serde_json::from_str(&text)?;
            verify_catalog_manifest(&cat, &trusted)?;
            println!("OK  catalog verified against trusted manifest");
            Ok(ExitCode::SUCCESS)
        }
        EvidenceCommands::Digest { catalog, report } => {
            let cat = EvidenceCatalog::read_json(&catalog)?;
            validate_or_err(&cat)?;
            let digest = cat.compute_digest()?;
            let man = EvidenceCatalogManifest::from_catalog(&cat)?;
            println!("catalog_digest: {digest}");
            println!("{}", serde_json::to_string_pretty(&man)?);
            if report {
                println!("{}", cat.evidence_report()?);
            }
            Ok(ExitCode::SUCCESS)
        }
        EvidenceCommands::WriteFixture { output } => {
            let cat = nullwake_sim::evidence::case_syn_001()?;
            if let Some(parent) = output.parent() {
                fs::create_dir_all(parent)?;
            }
            cat.write_json(&output)?;
            let man = EvidenceCatalogManifest::from_catalog(&cat)?;
            let man_path = output.with_extension("manifest.json");
            fs::write(&man_path, serde_json::to_string_pretty(&man)?)?;
            println!(
                "wrote fixture {} digest={}",
                output.display(),
                man.catalog_digest
            );
            println!("wrote manifest {}", man_path.display());
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn format_category(s: &nullwake_sim::evidence::SourceRecord) -> String {
    serde_json::to_value(s.category)
        .ok()
        .and_then(|v| v.as_str().map(|x| x.to_string()))
        .unwrap_or_else(|| format!("{:?}", s.category))
}

fn parse_entity(kind: &str, id: &str) -> std::result::Result<EntityRef, NullwakeError> {
    match kind {
        "source" => Ok(EntityRef::source(id)),
        "evidence" => Ok(EntityRef::evidence(id)),
        "claim" => Ok(EntityRef::claim(id)),
        _ => Err(NullwakeError::Validation(format!(
            "unknown entity kind '{kind}'; expected source|evidence|claim"
        ))),
    }
}

fn execute_run(
    config_path: &Path,
    seed: Option<u64>,
    output: Option<PathBuf>,
) -> std::result::Result<ExitCode, NullwakeError> {
    let mut cfg = ExperimentConfig::load_toml(config_path)?;
    if let Some(seed) = seed {
        cfg = cfg.with_seed(seed);
    }

    let out_dir = output.unwrap_or_else(|| PathBuf::from("runs").join(&cfg.experiment_id));
    fs::create_dir_all(&out_dir)?;

    // Persist the effective (possibly seed-overridden) config for replay.
    let effective_config_path = out_dir.join("config.toml");
    cfg.save_toml(&effective_config_path)?;

    let wall = wall_clock_iso8601();
    let host = hostname();
    let bundle =
        SimulationEngine::run_bundle(&cfg, wall, Some(out_dir.display().to_string()), host)?;

    let result_path = out_dir.join("result.json");
    bundle.write_json(&result_path)?;

    println!("run complete");
    println!("  experiment_id: {}", cfg.experiment_id);
    println!("  ticks: {}", bundle.result.ticks_completed);
    println!("  remainder_seconds: {}", bundle.result.remainder_seconds);
    println!("  final_state_hash: {}", bundle.result.final_state_hash);
    println!("  agents: {}", bundle.result.agents.len());
    for agent in &bundle.result.agents {
        println!(
            "    {} final=({:.6}, {:.6}) status={:?}",
            agent.agent_id,
            agent.final_state.position.x_m,
            agent.final_state.position.y_m,
            agent.final_state.movement_status
        );
    }
    println!("  action_events: {}", bundle.result.action_events.len());
    println!("  output: {}", out_dir.display());
    Ok(ExitCode::SUCCESS)
}

fn wall_clock_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

fn hostname() -> Option<String> {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
}
