use mockpilot_core::stub::graphql::{GraphqlOperationType, GraphqlStub};
use mockpilot_core::stub::ResponseBody;
use mockpilot_storage::traits::Storage;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// A parsed GraphQL request body.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphqlRequest {
    pub query: String,
    #[serde(default)]
    pub variables: Option<serde_json::Value>,
    #[serde(default)]
    pub operation_name: Option<String>,
}

/// Parsed information extracted from a GraphQL query string.
#[derive(Debug, Clone)]
pub struct ParsedGraphqlQuery {
    pub operation_type: Option<GraphqlOperationType>,
    pub operation_name: Option<String>,
    pub variables: HashMap<String, serde_json::Value>,
}

/// Parse a GraphQL request body from JSON.
pub fn parse_graphql_body(body: &str) -> Result<GraphqlRequest, String> {
    serde_json::from_str(body).map_err(|e| format!("Invalid GraphQL request body: {}", e))
}

/// Extract operation type from the first keyword of a GraphQL query string.
pub fn parse_operation_type(query: &str) -> Option<GraphqlOperationType> {
    let trimmed = query.trim_start();
    // Skip leading comments and whitespace
    let first_word = trimmed
        .split(|c: char| c.is_whitespace() || c == '{' || c == '(')
        .next()?;

    match first_word.to_lowercase().as_str() {
        "query" => Some(GraphqlOperationType::Query),
        "mutation" => Some(GraphqlOperationType::Mutation),
        "subscription" => Some(GraphqlOperationType::Subscription),
        // If the query starts with '{', it's a shorthand query
        _ if trimmed.starts_with('{') => Some(GraphqlOperationType::Query),
        _ => None,
    }
}

/// Parse a full GraphQL request into its components.
pub fn parse_graphql_request(request: &GraphqlRequest) -> ParsedGraphqlQuery {
    let operation_type = parse_operation_type(&request.query);

    // Use operationName from the request body if present, otherwise try to
    // extract from the query string
    let operation_name = request
        .operation_name
        .clone()
        .or_else(|| extract_operation_name(&request.query));

    let variables = match &request.variables {
        Some(serde_json::Value::Object(map)) => map
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        _ => HashMap::new(),
    };

    ParsedGraphqlQuery {
        operation_type,
        operation_name,
        variables,
    }
}

/// Try to extract the operation name from a query string.
/// E.g., "query GetUser($id: ID!) { ... }" -> "GetUser"
fn extract_operation_name(query: &str) -> Option<String> {
    let trimmed = query.trim_start();
    // Skip the operation keyword
    let after_keyword = if trimmed.starts_with("query")
        || trimmed.starts_with("mutation")
        || trimmed.starts_with("subscription")
    {
        let idx = trimmed.find(|c: char| c.is_whitespace())?;
        trimmed[idx..].trim_start()
    } else {
        return None;
    };

    // The operation name is the next identifier before '(' or '{'
    let name: String = after_keyword
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();

    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Match a parsed GraphQL request against a GraphQL stub.
pub fn match_graphql_stub(
    stub: &GraphqlStub,
    parsed: &ParsedGraphqlQuery,
) -> bool {
    // Check operation type
    if let Some(ref expected_type) = stub.operation_type {
        match &parsed.operation_type {
            Some(actual_type) if actual_type == expected_type => {}
            _ => return false,
        }
    }

    // Check operation name using StringPattern matching
    if let Some(ref name_pattern) = stub.operation_name {
        let actual_name = parsed.operation_name.as_deref();
        let result = name_pattern.matches(actual_name);
        if !result.is_exact {
            return false;
        }
    }

    // Check variable patterns
    for (var_name, pattern) in &stub.variable_patterns {
        let var_value = parsed
            .variables
            .get(var_name)
            .map(|v| match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            });
        let result = pattern.matches(var_value.as_deref());
        if !result.is_exact {
            return false;
        }
    }

    true
}

/// Handle a GraphQL request by finding matching stubs and returning a response.
pub async fn handle_graphql_request(
    storage: &Arc<Storage>,
    body: &str,
) -> GraphqlResponse {
    // Parse the request
    let gql_request = match parse_graphql_body(body) {
        Ok(req) => req,
        Err(e) => {
            return GraphqlResponse::error(&format!("Failed to parse GraphQL request: {}", e));
        }
    };

    let parsed = parse_graphql_request(&gql_request);

    // Find matching stubs
    let stubs = match storage.graphql_stubs.get_all().await {
        Ok(stubs) => stubs,
        Err(e) => {
            return GraphqlResponse::error(&format!("Storage error: {}", e));
        }
    };

    for stub in &stubs {
        if match_graphql_stub(stub, &parsed) {
            return GraphqlResponse::from_stub(stub);
        }
    }

    GraphqlResponse::error("No matching GraphQL stub found")
}

/// Try to handle a request as GraphQL: returns `Some(response)` only if the
/// body parses as a GraphQL request (has a non-empty `query`) AND a stored
/// `GraphqlStub` matches it. Returns `None` otherwise so the caller can fall
/// through to normal HTTP stub matching.
///
/// Unlike [`handle_graphql_request`], this does not hard-route by path and does
/// not synthesize an error response when nothing matches — letting a plain HTTP
/// stub on `/graphql` (or a GraphQL stub at `/api/graphql`) work as expected.
pub async fn try_handle_graphql_request(
    storage: &Arc<Storage>,
    body: &str,
) -> Option<GraphqlResponse> {
    let gql_request = parse_graphql_body(body).ok()?;
    if gql_request.query.trim().is_empty() {
        return None;
    }

    let parsed = parse_graphql_request(&gql_request);
    let stubs = storage.graphql_stubs.get_all().await.ok()?;

    stubs
        .iter()
        .find(|stub| match_graphql_stub(stub, &parsed))
        .map(GraphqlResponse::from_stub)
}

/// A GraphQL response to send back to the client.
#[derive(Debug, Clone, Serialize)]
pub struct GraphqlResponse {
    pub status: u16,
    pub body: String,
    pub content_type: String,
}

impl GraphqlResponse {
    pub fn error(message: &str) -> Self {
        let body = serde_json::json!({
            "errors": [{
                "message": message,
                "extensions": {
                    "code": "NO_MATCHING_STUB"
                }
            }]
        });
        Self {
            status: 200, // GraphQL errors are typically returned as 200
            body: serde_json::to_string(&body).unwrap_or_default(),
            content_type: "application/json".to_string(),
        }
    }

    pub fn from_stub(stub: &GraphqlStub) -> Self {
        let body = match &stub.response.body {
            Some(ResponseBody::Json(v)) => serde_json::to_string(v).unwrap_or_default(),
            Some(ResponseBody::Literal(s)) => s.clone(),
            Some(ResponseBody::Template(t)) => {
                // For templates we just return the raw template here;
                // full template rendering would need the template engine
                t.clone()
            }
            _ => r#"{"data":null}"#.to_string(),
        };

        Self {
            status: stub.response.status,
            body,
            content_type: "application/json".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockpilot_core::matching::StringPattern;
    use mockpilot_core::stub::ResponseDefinition;

    #[test]
    fn parse_query_operation_type() {
        assert_eq!(
            parse_operation_type("query GetUser { user { name } }"),
            Some(GraphqlOperationType::Query)
        );
        assert_eq!(
            parse_operation_type("mutation CreateUser { createUser { id } }"),
            Some(GraphqlOperationType::Mutation)
        );
        assert_eq!(
            parse_operation_type("subscription OnMessage { message { text } }"),
            Some(GraphqlOperationType::Subscription)
        );
        // Shorthand query
        assert_eq!(
            parse_operation_type("{ user { name } }"),
            Some(GraphqlOperationType::Query)
        );
    }

    #[test]
    fn parse_operation_type_with_whitespace() {
        assert_eq!(
            parse_operation_type("  query GetUser { user { name } }"),
            Some(GraphqlOperationType::Query)
        );
        assert_eq!(
            parse_operation_type("\n  mutation CreateUser { createUser { id } }"),
            Some(GraphqlOperationType::Mutation)
        );
    }

    #[test]
    fn parse_graphql_body_valid() {
        let body = r#"{"query": "query GetUser($id: ID!) { user(id: $id) { name } }", "variables": {"id": "123"}, "operationName": "GetUser"}"#;
        let result = parse_graphql_body(body).unwrap();
        assert_eq!(result.operation_name, Some("GetUser".to_string()));
        assert!(result.variables.is_some());
    }

    #[test]
    fn parse_graphql_body_minimal() {
        let body = r#"{"query": "{ users { name } }"}"#;
        let result = parse_graphql_body(body).unwrap();
        assert!(result.operation_name.is_none());
        assert!(result.variables.is_none());
    }

    #[test]
    fn parse_graphql_body_invalid() {
        let result = parse_graphql_body("not json");
        assert!(result.is_err());
    }

    #[test]
    fn parse_full_graphql_request() {
        let request = GraphqlRequest {
            query: "query GetUser($id: ID!) { user(id: $id) { name } }".to_string(),
            variables: Some(serde_json::json!({"id": "123"})),
            operation_name: Some("GetUser".to_string()),
        };

        let parsed = parse_graphql_request(&request);
        assert_eq!(parsed.operation_type, Some(GraphqlOperationType::Query));
        assert_eq!(parsed.operation_name, Some("GetUser".to_string()));
        assert_eq!(
            parsed.variables.get("id"),
            Some(&serde_json::json!("123"))
        );
    }

    #[test]
    fn extract_operation_name_from_query() {
        assert_eq!(
            extract_operation_name("query GetUser($id: ID!) { user(id: $id) { name } }"),
            Some("GetUser".to_string())
        );
        assert_eq!(
            extract_operation_name("mutation CreatePost { createPost { id } }"),
            Some("CreatePost".to_string())
        );
        assert_eq!(
            extract_operation_name("query { users { name } }"),
            None
        );
        assert_eq!(
            extract_operation_name("{ users { name } }"),
            None
        );
    }

    #[test]
    fn match_stub_by_operation_type() {
        let stub = GraphqlStub {
            id: uuid::Uuid::new_v4(),
            name: None,
            operation_type: Some(GraphqlOperationType::Query),
            operation_name: None,
            variable_patterns: HashMap::new(),
            response: ResponseDefinition::default(),
        };

        let query_parsed = ParsedGraphqlQuery {
            operation_type: Some(GraphqlOperationType::Query),
            operation_name: Some("GetUser".to_string()),
            variables: HashMap::new(),
        };

        let mutation_parsed = ParsedGraphqlQuery {
            operation_type: Some(GraphqlOperationType::Mutation),
            operation_name: Some("CreateUser".to_string()),
            variables: HashMap::new(),
        };

        assert!(match_graphql_stub(&stub, &query_parsed));
        assert!(!match_graphql_stub(&stub, &mutation_parsed));
    }

    #[test]
    fn match_stub_by_operation_name() {
        let stub = GraphqlStub {
            id: uuid::Uuid::new_v4(),
            name: None,
            operation_type: None,
            operation_name: Some(StringPattern::EqualTo("GetUser".to_string())),
            variable_patterns: HashMap::new(),
            response: ResponseDefinition::default(),
        };

        let matching = ParsedGraphqlQuery {
            operation_type: Some(GraphqlOperationType::Query),
            operation_name: Some("GetUser".to_string()),
            variables: HashMap::new(),
        };

        let non_matching = ParsedGraphqlQuery {
            operation_type: Some(GraphqlOperationType::Query),
            operation_name: Some("GetPost".to_string()),
            variables: HashMap::new(),
        };

        assert!(match_graphql_stub(&stub, &matching));
        assert!(!match_graphql_stub(&stub, &non_matching));
    }

    #[test]
    fn match_stub_by_operation_name_regex() {
        let stub = GraphqlStub {
            id: uuid::Uuid::new_v4(),
            name: None,
            operation_type: None,
            operation_name: Some(StringPattern::Matches("Get.*".to_string())),
            variable_patterns: HashMap::new(),
            response: ResponseDefinition::default(),
        };

        let matching = ParsedGraphqlQuery {
            operation_type: Some(GraphqlOperationType::Query),
            operation_name: Some("GetUser".to_string()),
            variables: HashMap::new(),
        };

        let non_matching = ParsedGraphqlQuery {
            operation_type: Some(GraphqlOperationType::Mutation),
            operation_name: Some("CreateUser".to_string()),
            variables: HashMap::new(),
        };

        assert!(match_graphql_stub(&stub, &matching));
        assert!(!match_graphql_stub(&stub, &non_matching));
    }

    #[test]
    fn match_stub_by_variables() {
        let mut variable_patterns = HashMap::new();
        variable_patterns.insert(
            "id".to_string(),
            StringPattern::EqualTo("123".to_string()),
        );

        let stub = GraphqlStub {
            id: uuid::Uuid::new_v4(),
            name: None,
            operation_type: Some(GraphqlOperationType::Query),
            operation_name: Some(StringPattern::EqualTo("GetUser".to_string())),
            variable_patterns,
            response: ResponseDefinition::default(),
        };

        let matching = ParsedGraphqlQuery {
            operation_type: Some(GraphqlOperationType::Query),
            operation_name: Some("GetUser".to_string()),
            variables: {
                let mut v = HashMap::new();
                v.insert("id".to_string(), serde_json::json!("123"));
                v
            },
        };

        let non_matching = ParsedGraphqlQuery {
            operation_type: Some(GraphqlOperationType::Query),
            operation_name: Some("GetUser".to_string()),
            variables: {
                let mut v = HashMap::new();
                v.insert("id".to_string(), serde_json::json!("456"));
                v
            },
        };

        assert!(match_graphql_stub(&stub, &matching));
        assert!(!match_graphql_stub(&stub, &non_matching));
    }

    #[test]
    fn match_stub_with_no_constraints() {
        let stub = GraphqlStub {
            id: uuid::Uuid::new_v4(),
            name: None,
            operation_type: None,
            operation_name: None,
            variable_patterns: HashMap::new(),
            response: ResponseDefinition::default(),
        };

        let parsed = ParsedGraphqlQuery {
            operation_type: Some(GraphqlOperationType::Query),
            operation_name: Some("Anything".to_string()),
            variables: HashMap::new(),
        };

        // A stub with no constraints matches everything
        assert!(match_graphql_stub(&stub, &parsed));
    }

    #[test]
    fn graphql_response_error() {
        let resp = GraphqlResponse::error("test error");
        assert_eq!(resp.status, 200);
        let body: serde_json::Value = serde_json::from_str(&resp.body).unwrap();
        assert!(body["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("test error"));
    }

    #[test]
    fn test_empty_query_string() {
        // An empty string should not match any known operation type
        let result = parse_operation_type("");
        assert_eq!(result, None);
    }

    #[test]
    fn test_malformed_graphql_body() {
        // Malformed GraphQL body should return an error, not crash
        let body = r#"{"query": "{ unclosed"}"#;
        let result = parse_graphql_body(body);
        // This is valid JSON even though the query is malformed GraphQL,
        // so it should parse successfully as a GraphqlRequest
        assert!(result.is_ok());
        let req = result.unwrap();
        assert_eq!(req.query, "{ unclosed");
        // Parsing the request should still work without crashing
        let parsed = parse_graphql_request(&req);
        // Shorthand query starting with '{'
        assert_eq!(parsed.operation_type, Some(GraphqlOperationType::Query));
    }

    #[test]
    fn test_query_without_operation_name() {
        let body = r#"{"query": "{ users { id } }"}"#;
        let result = parse_graphql_body(body).unwrap();
        assert!(result.operation_name.is_none());

        let parsed = parse_graphql_request(&result);
        // Shorthand query "{ ... }" has no operation name
        assert_eq!(parsed.operation_name, None);
        assert_eq!(parsed.operation_type, Some(GraphqlOperationType::Query));
    }

    #[test]
    fn test_subscription_type_parsing() {
        let result = parse_operation_type("subscription OnData { data { id } }");
        assert_eq!(result, Some(GraphqlOperationType::Subscription));
    }

    #[test]
    fn test_null_variables() {
        let body = r#"{"query": "query Test { users { id } }", "variables": null}"#;
        let result = parse_graphql_body(body).unwrap();
        // variables field is present but null
        assert!(result.variables.is_none());

        let parsed = parse_graphql_request(&result);
        // With null variables, the variables map should be empty
        assert!(parsed.variables.is_empty());
        assert_eq!(parsed.operation_type, Some(GraphqlOperationType::Query));
        assert_eq!(parsed.operation_name, Some("Test".to_string()));
    }

    #[test]
    fn graphql_response_from_stub() {
        let stub = GraphqlStub {
            id: uuid::Uuid::new_v4(),
            name: None,
            operation_type: None,
            operation_name: None,
            variable_patterns: HashMap::new(),
            response: ResponseDefinition {
                status: 200,
                body: Some(ResponseBody::Json(serde_json::json!({
                    "data": { "user": { "name": "Alice" } }
                }))),
                ..Default::default()
            },
        };

        let resp = GraphqlResponse::from_stub(&stub);
        assert_eq!(resp.status, 200);
        let body: serde_json::Value = serde_json::from_str(&resp.body).unwrap();
        assert_eq!(body["data"]["user"]["name"], "Alice");
    }
}
