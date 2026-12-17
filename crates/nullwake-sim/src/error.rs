use thiserror::Error;

#[derive(Debug, Error)]
pub enum NullwakeError {
    #[error("configuration error: {0}")]
    Config(String),

    #[error("validation error: {0}")]
    Validation(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("serialization error: {0}")]
    Serialize(String),

    #[error("decision replay error: {0}")]
    DecisionReplay(String),

    #[error("policy failure: {0}")]
    PolicyFailure(String),

    #[error("inference error: {0}")]
    Inference(String),
}

pub type Result<T> = std::result::Result<T, NullwakeError>;
