//! Errors for CASE-002 Voynich Manuscript evidence and transcription processing.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum VoynichError {
    #[error("validation error: {0}")]
    Validation(String),

    #[error("integrity mismatch: {0}")]
    IntegrityMismatch(String),

    #[error("IVTFF parse error: {0}")]
    Parse(String),

    #[error("unsupported symbol '{symbol}' at {folio}:{locus} (byte offset {byte_offset})")]
    UnsupportedSymbol {
        folio: String,
        locus: String,
        byte_offset: usize,
        symbol: String,
    },

    #[error("normalization error: {0}")]
    Normalization(String),

    #[error("provenance error: {0}")]
    Provenance(String),

    #[error("research foundation error: {0}")]
    Research(#[from] nullwake_research::ResearchError),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, VoynichError>;
