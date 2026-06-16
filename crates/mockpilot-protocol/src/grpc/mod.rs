use mockpilot_core::stub::grpc::GrpcStub;
use mockpilot_storage::traits::Storage;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

/// A gRPC response constructed from a matched stub.
#[derive(Debug, Clone, Serialize)]
pub struct GrpcResponse {
    pub body: serde_json::Value,
    pub grpc_status: i32,
    pub delay_ms: Option<u64>,
}

impl GrpcResponse {
    pub fn from_stub(stub: &GrpcStub) -> Self {
        Self {
            body: stub.response_json.clone(),
            grpc_status: stub.grpc_status,
            delay_ms: stub.delay_ms,
        }
    }

    pub fn error(status: i32, message: &str) -> Self {
        Self {
            body: serde_json::json!({
                "error": message,
                "grpcStatus": status,
            }),
            grpc_status: status,
            delay_ms: None,
        }
    }
}

pub struct GrpcHandler;

impl GrpcHandler {
    /// Check if a request is a gRPC request based on headers.
    /// gRPC requests have content-type containing "grpc".
    pub fn is_grpc_request(headers: &HashMap<String, String>) -> bool {
        headers
            .get("content-type")
            .map_or(false, |ct| ct.contains("grpc"))
    }

    /// Handle a gRPC request by matching against stored gRPC stubs.
    ///
    /// Parses the service name and method from the URL path (/{service}/{method}),
    /// looks up matching stubs, and optionally matches against the request body.
    pub async fn handle(
        storage: &Arc<Storage>,
        path: &str,
        body: Option<&str>,
    ) -> Option<GrpcResponse> {
        // Parse /service.Name/MethodName from path
        let trimmed = path.trim_start_matches('/');
        let parts: Vec<&str> = trimmed.splitn(2, '/').collect();
        if parts.len() != 2 {
            return None;
        }
        let (service, method) = (parts[0], parts[1]);

        if service.is_empty() || method.is_empty() {
            return None;
        }

        let stubs = storage
            .grpc_stubs
            .find_by_service_method(service, method)
            .await
            .ok()?;

        for stub in &stubs {
            if let Some(ref pattern) = stub.request_match {
                // If the stub has a request pattern, check it against the body
                let result = pattern.matches(body);
                if result.is_exact {
                    return Some(GrpcResponse::from_stub(stub));
                }
            } else {
                // No request pattern means match any request
                return Some(GrpcResponse::from_stub(stub));
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockpilot_core::matching::StringPattern;
    use mockpilot_core::stub::grpc::GrpcStub;
    use mockpilot_storage::memory::create_memory_storage;

    #[test]
    fn is_grpc_request_detects_grpc() {
        let mut headers = HashMap::new();
        headers.insert("content-type".to_string(), "application/grpc".to_string());
        assert!(GrpcHandler::is_grpc_request(&headers));

        headers.insert(
            "content-type".to_string(),
            "application/grpc+json".to_string(),
        );
        assert!(GrpcHandler::is_grpc_request(&headers));
    }

    #[test]
    fn is_grpc_request_rejects_non_grpc() {
        let mut headers = HashMap::new();
        headers.insert(
            "content-type".to_string(),
            "application/json".to_string(),
        );
        assert!(!GrpcHandler::is_grpc_request(&headers));

        let empty_headers = HashMap::new();
        assert!(!GrpcHandler::is_grpc_request(&empty_headers));
    }

    #[tokio::test]
    async fn handle_matches_stub_without_request_pattern() {
        let storage = Arc::new(create_memory_storage());
        let stub = GrpcStub::new(
            "mypackage.UserService".to_string(),
            "GetUser".to_string(),
            serde_json::json!({"id": "123", "name": "Alice"}),
        );
        storage.grpc_stubs.insert(&stub).await.unwrap();

        let response = GrpcHandler::handle(&storage, "/mypackage.UserService/GetUser", None).await;
        assert!(response.is_some());
        let resp = response.unwrap();
        assert_eq!(resp.grpc_status, 0);
        assert_eq!(resp.body["name"], "Alice");
    }

    #[tokio::test]
    async fn handle_matches_stub_with_request_pattern() {
        let storage = Arc::new(create_memory_storage());
        let mut stub = GrpcStub::new(
            "mypackage.UserService".to_string(),
            "GetUser".to_string(),
            serde_json::json!({"id": "123", "name": "Alice"}),
        );
        stub.request_match = Some(StringPattern::Contains("123".to_string()));
        storage.grpc_stubs.insert(&stub).await.unwrap();

        // Matching body
        let response = GrpcHandler::handle(
            &storage,
            "/mypackage.UserService/GetUser",
            Some(r#"{"id":"123"}"#),
        )
        .await;
        assert!(response.is_some());

        // Non-matching body
        let response = GrpcHandler::handle(
            &storage,
            "/mypackage.UserService/GetUser",
            Some(r#"{"id":"456"}"#),
        )
        .await;
        assert!(response.is_none());
    }

    #[tokio::test]
    async fn handle_returns_none_for_unknown_service() {
        let storage = Arc::new(create_memory_storage());
        let stub = GrpcStub::new(
            "mypackage.UserService".to_string(),
            "GetUser".to_string(),
            serde_json::json!({}),
        );
        storage.grpc_stubs.insert(&stub).await.unwrap();

        let response =
            GrpcHandler::handle(&storage, "/other.Service/GetUser", None).await;
        assert!(response.is_none());
    }

    #[tokio::test]
    async fn handle_returns_none_for_invalid_path() {
        let storage = Arc::new(create_memory_storage());

        let response = GrpcHandler::handle(&storage, "/invalid", None).await;
        assert!(response.is_none());

        let response = GrpcHandler::handle(&storage, "", None).await;
        assert!(response.is_none());

        let response = GrpcHandler::handle(&storage, "/", None).await;
        assert!(response.is_none());
    }

    #[tokio::test]
    async fn handle_with_grpc_status() {
        let storage = Arc::new(create_memory_storage());
        let mut stub = GrpcStub::new(
            "mypackage.UserService".to_string(),
            "GetUser".to_string(),
            serde_json::json!({"error": "user not found"}),
        );
        stub.grpc_status = 5; // NOT_FOUND
        storage.grpc_stubs.insert(&stub).await.unwrap();

        let response = GrpcHandler::handle(&storage, "/mypackage.UserService/GetUser", None).await;
        assert!(response.is_some());
        let resp = response.unwrap();
        assert_eq!(resp.grpc_status, 5);
    }

    #[tokio::test]
    async fn handle_with_delay() {
        let storage = Arc::new(create_memory_storage());
        let mut stub = GrpcStub::new(
            "mypackage.UserService".to_string(),
            "GetUser".to_string(),
            serde_json::json!({}),
        );
        stub.delay_ms = Some(50);
        storage.grpc_stubs.insert(&stub).await.unwrap();

        let response = GrpcHandler::handle(&storage, "/mypackage.UserService/GetUser", None).await;
        assert!(response.is_some());
        assert_eq!(response.unwrap().delay_ms, Some(50));
    }

    #[test]
    fn grpc_response_error() {
        let resp = GrpcResponse::error(2, "Unknown error");
        assert_eq!(resp.grpc_status, 2);
        assert_eq!(resp.body["error"], "Unknown error");
        assert!(resp.delay_ms.is_none());
    }
}
