//! M6B quantitative uncertainty: intervals, distributions, dependencies, constraints.
//!
//! Separate from M6A evidence storage and from authoritative simulation physics.
//! A bounded possibility is not a probability model.
//! Shared provenance is not a correlation coefficient.
//! Unknown is not a missing number waiting for a default.

pub mod catalog;
pub mod classification;
pub mod constraint;
pub mod dependency;
pub mod distribution;
pub mod fixture;
pub mod interval;
pub mod model;
pub mod quantity;
pub mod transform;
pub mod validation;

pub use catalog::{UncertaintyCatalog, UncertaintyCatalogManifest, UNC_CATALOG_SCHEMA_VERSION};
pub use classification::UncertaintyKind;
pub use constraint::{
    AdmissibilityConstraint, ConstraintEval, ConstraintKind, CONSTRAINT_SCHEMA_VERSION,
};
pub use dependency::{
    DependencyDeclaration, DependencyKind, StatisticalRelation, DEPENDENCY_SCHEMA_VERSION,
};
pub use distribution::{
    DiscreteWeighted, DistributionFamily, DistributionSpec, NormalDist, TriangularDist,
    UniformDist, DIST_SCHEMA_VERSION,
};
pub use fixture::case_syn_001_uncertainty;
pub use interval::{BoundEndpoint, BoundedInterval, IntervalOpResult, INTERVAL_SCHEMA_VERSION};
pub use model::{
    DiscreteAlternativeSet, ModelAlternative, UncertaintyModel, UncertaintyRepresentation,
    MODEL_SCHEMA_VERSION,
};
pub use quantity::{Dimension, QuantityUnit, UnitKind};
pub use transform::{
    AffineTransform, DerivedQuantityRequest, TransformResult, TRANSFORM_SCHEMA_VERSION,
};
pub use validation::{UncIssue, UncValidationReport};
