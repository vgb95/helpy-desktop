use thiserror::Error;

/// Unified result type for Helpy backend operations.
pub type HelpyResult<T> = Result<T, HelpyError>;

/// Top-level error enum returned across backend modules and Tauri IPC commands.
#[derive(Debug, Error)]
pub enum HelpyError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("invalid state transition from {from} to {to}")]
    InvalidTransition { from: String, to: String },

    #[error("not found: {0}")]
    NotFound(String),

    #[error("validation error: {0}")]
    Validation(String),

    #[error("audio error: {0}")]
    Audio(String),

    #[error("inference error: {0}")]
    Inference(String),

    #[error("llm error: {0}")]
    Llm(String),

    #[error("secret store error: {0}")]
    SecretStore(String),

    #[error("connector error: {0}")]
    Connector(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

impl serde::Serialize for HelpyError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}
