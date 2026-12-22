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
