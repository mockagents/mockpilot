use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::matching::StringPattern;

/// A stub definition for matching gRPC requests (JSON-encoded, not protobuf).
///
/// gRPC uses HTTP/2 with POST to `/{service}/{method}`.
/// We only support JSON encoding (grpc+json) for simplicity.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrpcStub {
    pub id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Fully qualified service name, e.g. "mypackage.MyService"
    pub service: String,
    /// Method name, e.g. "GetUser"
    pub method: String,
    /// Optional pattern to match against the JSON request body
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_match: Option<StringPattern>,
    /// JSON response body to return
    pub response_json: serde_json::Value,
    /// gRPC status code: 0 = OK, 5 = NOT_FOUND, etc.
    #[serde(default)]
    pub grpc_status: i32,
    /// Optional delay in milliseconds before responding
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<u64>,
}

impl GrpcStub {
    pub fn new(service: String, method: String, response_json: serde_json::Value) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: None,
            service,
            method,
            request_match: None,
            response_json,
            grpc_status: 0,
            delay_ms: None,
        }
    }

    /// Returns the full gRPC method path, e.g. "/mypackage.MyService/GetUser"
    pub fn full_method_path(&self) -> String {
        format!("/{}/{}", self.service, self.method)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_grpc_stub() {
        let stub = GrpcStub::new(
            "mypackage.UserService".to_string(),
            "GetUser".to_string(),
            serde_json::json!({"id": "123", "name": "Alice"}),
        );
        assert_eq!(stub.service, "mypackage.UserService");
        assert_eq!(stub.method, "GetUser");
        assert_eq!(stub.grpc_status, 0);
        assert!(stub.name.is_none());
        assert!(stub.request_match.is_none());
        assert!(stub.delay_ms.is_none());
    }

    #[test]
    fn full_method_path() {
        let stub = GrpcStub::new(
            "mypackage.UserService".to_string(),
            "GetUser".to_string(),
            serde_json::json!({}),
        );
        assert_eq!(
            stub.full_method_path(),
            "/mypackage.UserService/GetUser"
        );
    }

    #[test]
    fn serialize_deserialize_roundtrip() {
        let mut stub = GrpcStub::new(
            "mypackage.UserService".to_string(),
            "GetUser".to_string(),
            serde_json::json!({"id": "123", "name": "Alice"}),
        );
        stub.name = Some("Get user stub".to_string());
        stub.grpc_status = 0;
        stub.delay_ms = Some(100);
        stub.request_match = Some(StringPattern::EqualTo(r#"{"id":"123"}"#.to_string()));

        let json = serde_json::to_string_pretty(&stub).unwrap();
        let deserialized: GrpcStub = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.id, stub.id);
        assert_eq!(deserialized.name, Some("Get user stub".to_string()));
        assert_eq!(deserialized.service, "mypackage.UserService");
        assert_eq!(deserialized.method, "GetUser");
        assert_eq!(deserialized.grpc_status, 0);
        assert_eq!(deserialized.delay_ms, Some(100));
    }

    #[test]
    fn grpc_status_defaults_to_zero() {
        let json = r#"{
            "id": "00000000-0000-0000-0000-000000000001",
            "service": "test.Service",
            "method": "Test",
            "responseJson": {}
        }"#;
        let stub: GrpcStub = serde_json::from_str(json).unwrap();
        assert_eq!(stub.grpc_status, 0);
    }
}
