//! Domain-neutral errors for multi-case research orchestration.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ResearchError {
    #[error("validation error: {0}")]
    Validation(String),

    #[error("lifecycle violation: {0}")]
    LifecycleViolation(String),

    #[error("namespace violation: {0}")]
    NamespaceViolation(String),

    #[error("registry error: {0}")]
    Registry(String),

    #[error("integrity mismatch: {0}")]
    IntegrityMismatch(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),
}

pub type Result<T> = std::result::Result<T, ResearchError>;
