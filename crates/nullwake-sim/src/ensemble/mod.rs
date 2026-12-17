//! M6C: reviewed parameter binding, reproducible ensembles, sensitivity.
//!
//! Pipeline: Evidence → Uncertainty Model → Reviewed Binding → Scenario Assignment
//! → Validated Config → Authoritative Run → Outcome → Sensitivity Report.
//!
//! A simulated outcome is not evidence that its generating scenario occurred.
//! Probability summaries require an explicit joint model — grids are not samples.

pub mod ensemble_report;
pub mod ensemble_validation;
pub mod execution;
pub mod fixture;
pub mod outcome;
pub mod parameter_binding;
pub mod sampling;
pub mod scenario_design;
pub mod sensitivity;

pub use ensemble_report::{
    build_report, manifest_from_report, verify_manifest, EnsembleManifest, EnsembleReport,
    ENSEMBLE_MANIFEST_SCHEMA_VERSION, ENSEMBLE_REPORT_SCHEMA_VERSION,
};
pub use ensemble_validation::{validate_ensemble_spec, EnsembleValidationReport};
pub use execution::{
    execute_ensemble, execute_scenario, materialize_config, rerun_scenario_by_id,
    EnsembleRunResult, ScenarioExecutionRecord, ScenarioFailure, ScenarioFailureKind,
};
pub use fixture::{
    case_syn_001_ensemble_bindings, case_syn_001_ensemble_uncertainty, m6c_base_config,
};
pub use outcome::{
    extract_outcomes, AgentOutcome, CategoricalResourceOutcome, EnsembleOutcome, GroupOutcome,
    OUTCOME_SCHEMA_VERSION,
};
pub use parameter_binding::{
    apply_assignment, apply_binding_group, apply_transform, default_parameter_registry,
    BindingReviewStatus, BindingTransformation, ParameterBinding, ParameterBindingGroup,
    ParameterRegistry, ParameterTargetId, ParameterValue, ReviewedBindingRegistry,
    BINDING_SCHEMA_VERSION, PARAM_REGISTRY_SCHEMA_VERSION,
};
pub use sampling::{
    bits_to_open_unit, bits_to_open_unit_v1, draw_unit_interval, open_unit_from_k53,
    sample_discrete, sample_distribution, sample_normal, sample_seed, sample_triangular,
    sample_uniform, DomainSampler, SamplingError, RNG_ALGORITHM_VERSION, RNG_ALGORITHM_VERSION_V1,
};
pub use scenario_design::{
    generate_assignments, require_probability_design, EnsembleSpec, ExecutionMode,
    ScenarioAssignment, ScenarioDesign, ScenarioDesignMode, SCENARIO_SCHEMA_VERSION,
};
pub use sensitivity::{
    analyze_sensitivity, attach_factorial_effect, factorial_2x2, forward_difference,
    ClockQuantizationFinding, SensitivityReport, SENSITIVITY_SCHEMA_VERSION,
};
