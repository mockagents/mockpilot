mod generator;
mod parameters;
mod parser;

pub use generator::StubGenerator;
pub use parser::OpenApiParser;

use mockpilot_core::stub::StubMapping;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum OpenApiError {
    #[error("Parse error: {0}")]
    ParseError(String),
    #[error("Unsupported or invalid OpenAPI parameter: {0}")]
    ParameterError(String),
    #[error("Cannot generate OpenAPI stub: {0}")]
    GenerationError(String),
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    #[error("YAML error: {0}")]
    YamlError(#[from] serde_yaml::Error),
    #[error("JSON error: {0}")]
    JsonError(#[from] serde_json::Error),
}

/// Import an OpenAPI spec and generate stub mappings.
/// Supports both JSON and YAML formats.
pub fn import_from_string(spec_content: &str) -> Result<Vec<StubMapping>, OpenApiError> {
    let api = OpenApiParser::parse(spec_content)?;
    StubGenerator::try_generate(&api)
}

/// Import from a file path.
pub fn import_from_file(path: &str) -> Result<Vec<StubMapping>, OpenApiError> {
    let content = std::fs::read_to_string(path)?;
    import_from_string(&content)
}
