use openapiv3::OpenAPI;

use crate::OpenApiError;

pub struct OpenApiParser;

impl OpenApiParser {
    /// Parse an OpenAPI spec from a string (JSON or YAML).
    pub fn parse(content: &str) -> Result<OpenAPI, OpenApiError> {
        // Try JSON first, then YAML
        if let Ok(api) = serde_json::from_str::<OpenAPI>(content) {
            return Ok(api);
        }

        serde_yaml::from_str::<OpenAPI>(content)
            .map_err(|e| OpenApiError::ParseError(format!("Failed to parse OpenAPI spec: {}", e)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_minimal_json_spec() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Test API", "version": "1.0.0" },
            "paths": {
                "/users": {
                    "get": {
                        "responses": {
                            "200": {
                                "description": "OK"
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        assert_eq!(api.info.title, "Test API");
        assert!(!api.paths.paths.is_empty());
    }

    #[test]
    fn parse_yaml_spec() {
        let spec = r#"
openapi: "3.0.0"
info:
  title: Test API
  version: "1.0.0"
paths:
  /users:
    get:
      responses:
        "200":
          description: OK
"#;

        let api = OpenApiParser::parse(spec).unwrap();
        assert_eq!(api.info.title, "Test API");
    }
}
