use thiserror::Error;

#[derive(Error, Debug)]
pub enum MockPilotError {
    #[error("Stub not found: {0}")]
    StubNotFound(uuid::Uuid),

    #[error("Invalid pattern: {0}")]
    InvalidPattern(String),

    #[error("Invalid regex: {0}")]
    InvalidRegex(#[from] regex::Error),

    #[error("Template error: {0}")]
    TemplateError(String),

    #[error("JSON error: {0}")]
    JsonError(#[from] serde_json::Error),

    #[error("Scenario not found: {0}")]
    ScenarioNotFound(String),

    #[error("Configuration error: {0}")]
    ConfigError(String),

    #[error("Storage error: {0}")]
    StorageError(String),
}

pub type Result<T> = std::result::Result<T, MockPilotError>;
