//! Project Nullwake simulation core.
//!
//! Headless, deterministic environment, multi-agent support with peer sensing,
//! messaging (M4B), and shared-resource contention (M4C).
//! Live HTTP is feature-gated (`live-inference`).

pub mod action;
pub mod agent;
pub mod causal;
pub mod compare;
pub mod config;
pub mod controller;
pub mod coords;
pub mod decision;
pub mod engine;
pub mod ensemble;
pub mod env_fields;
pub mod environment;
pub mod error;
pub mod evidence;
pub mod hashutil;
pub mod hypothesis;
pub mod inference;
pub mod llm_policy;
pub mod m5e;
pub mod message;
pub mod observation;
pub mod output;
pub mod policy;
pub mod policy_compare;
pub mod prompt;
pub mod proposal;
pub mod provenance;
pub mod resolver;
pub mod resource;
pub mod rng;
pub mod space;
pub mod surface_path;
pub mod terrain;
pub mod thermal;
pub mod time;
pub mod uncertainty;
pub mod units;

pub use compare::CompareReport;
pub use config::ExperimentConfig;
pub use engine::SimulationEngine;
pub use error::{NullwakeError, Result};
pub use output::{RunBundle, SimulationResult};
pub use policy_compare::{PolicyCompareReport, PolicyRunMetrics};

/// Library API version aligned with config schema for M0–M4C.
pub const API_VERSION: &str = config::CONFIG_SCHEMA_VERSION;
