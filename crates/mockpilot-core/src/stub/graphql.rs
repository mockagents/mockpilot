use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::matching::StringPattern;
use crate::stub::ResponseDefinition;

/// The type of a GraphQL operation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlOperationType {
    Query,
    Mutation,
    Subscription,
}

/// A stub definition for matching GraphQL requests.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphqlStub {
    pub id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation_type: Option<GraphqlOperationType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation_name: Option<StringPattern>,
    #[serde(default)]
    pub variable_patterns: HashMap<String, StringPattern>,
    pub response: ResponseDefinition,
}

impl GraphqlStub {
    pub fn new(response: ResponseDefinition) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: None,
            operation_type: None,
            operation_name: None,
            variable_patterns: HashMap::new(),
            response,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stub::ResponseBody;

    #[test]
    fn create_graphql_stub() {
        let response = ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Json(serde_json::json!({
                "data": { "user": { "name": "Alice" } }
            }))),
            ..Default::default()
        };

        let stub = GraphqlStub::new(response);
        assert!(stub.name.is_none());
        assert!(stub.operation_type.is_none());
        assert!(stub.operation_name.is_none());
        assert!(stub.variable_patterns.is_empty());
    }

    #[test]
    fn serialize_deserialize_roundtrip() {
        let response = ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Json(serde_json::json!({
                "data": { "user": { "id": "123", "name": "Bob" } }
            }))),
            ..Default::default()
        };

        let mut stub = GraphqlStub::new(response);
        stub.name = Some("GetUser stub".to_string());
        stub.operation_type = Some(GraphqlOperationType::Query);
        stub.operation_name = Some(StringPattern::EqualTo("GetUser".to_string()));
        stub.variable_patterns.insert(
            "id".to_string(),
            StringPattern::EqualTo("123".to_string()),
        );

        let json = serde_json::to_string_pretty(&stub).unwrap();
        let deserialized: GraphqlStub = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.id, stub.id);
        assert_eq!(deserialized.name, Some("GetUser stub".to_string()));
        assert_eq!(
            deserialized.operation_type,
            Some(GraphqlOperationType::Query)
        );
    }

    #[test]
    fn operation_type_serialization() {
        let json = serde_json::to_string(&GraphqlOperationType::Query).unwrap();
        assert_eq!(json, "\"QUERY\"");

        let json = serde_json::to_string(&GraphqlOperationType::Mutation).unwrap();
        assert_eq!(json, "\"MUTATION\"");

        let json = serde_json::to_string(&GraphqlOperationType::Subscription).unwrap();
        assert_eq!(json, "\"SUBSCRIPTION\"");
    }
}
