//! Error types for `nullwake-vision`.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum VisionError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid TIFF format: {0}")]
    TiffFormat(String),
    #[error("unsupported TIFF feature: {0}")]
    UnsupportedTiff(String),
    #[error("raster dimension mismatch: {0}")]
    DimensionMismatch(String),
    #[error("invalid parameter: {0}")]
    InvalidParameter(String),
    #[error("registration failed: {0}")]
    RegistrationFailed(String),
    #[error("vision catalog error: {0}")]
    Catalog(String),
    #[error("research foundation error: {0}")]
    Research(#[from] nullwake_research::ResearchError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, VisionError>;
