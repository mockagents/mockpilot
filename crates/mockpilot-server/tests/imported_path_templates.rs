//! Import through the real admin HTTP API, then call the generated mock routes.
use std::sync::Arc;
use std::time::Duration;

use axum::{routing::any, Router};
use mockpilot_admin::routes::{admin_router, AdminState};
use mockpilot_core::matching::StubRouter;
use mockpilot_core::recording::{RecordingProcessor, RecordingState};
use mockpilot_core::template::TemplateEngine;
use mockpilot_protocol::http::handler::{AppState, HttpHandler};
use mockpilot_storage::memory::create_memory_storage;
use tokio::sync::RwLock;

struct TestServer {
    base_url: String,
    task: tokio::task::JoinHandle<()>,
}

impl TestServer {
    async fn start(app: Router) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self { base_url, task }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[tokio::test]
async fn imported_paths_serve_real_parameter_values_and_keep_static_paths_exact() {
    let storage = Arc::new(create_memory_storage());
    let router = Arc::new(RwLock::new(StubRouter::new()));
    let recording_state = Arc::new(RwLock::new(RecordingState::stopped()));
    let recording_processor = Arc::new(RwLock::new(RecordingProcessor::new(vec![], true)));
    let (event_tx, _) = tokio::sync::broadcast::channel(16);
    let admin_state = Arc::new(AdminState {
        storage: storage.clone(),
        router: router.clone(),
        recording_state: recording_state.clone(),
        recording_processor: recording_processor.clone(),
        event_tx,
        plugin_registry: Arc::new(RwLock::new(mockpilot_plugin::PluginRegistry::new(
            "plugins",
        ))),
        admin_api_key: None,
        admin_allowed_origins: vec![],
    });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let mock_state = Arc::new(AppState {
        storage: storage.clone(),
        router,
        template_engine: Arc::new(TemplateEngine::new()),
        recording_state,
        recording_processor,
        http_client: client.clone(),
        journal_max_entries: 100,
    });
    let admin = TestServer::start(admin_router(admin_state)).await;
    let mock = TestServer::start(
        Router::new()
            .fallback(any(HttpHandler::handle_request))
            .with_state(mock_state),
    )
    .await;
    let operation = serde_json::json!({
        "responses": {
            "200": { "description": "Imported response", "content": {
                "application/json": { "schema": { "type": "object", "properties": {
                    "marker": { "type": "string", "enum": ["imported"] }
                } } }
            } }
        }
    });
    let spec = serde_json::json!({
        "openapi": "3.0.3",
        "info": { "title": "Parameterized routes", "version": "1" },
        "paths": {
            "/users/{id}": { "get": operation.clone() },
            "/users/{id}/posts/{postId}": { "get": operation.clone() },
            "/status": { "get": operation }
        }
    });
    let response = client
        .post(format!("{}/openapi/import", admin.base_url))
        .json(&serde_json::json!({ "spec": spec.to_string() }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::CREATED);
    let imported: serde_json::Value = response.json().await.unwrap();
    assert_eq!(imported["stubs_created"], 3);

    for path in [
        "/users/42",
        "/users/alice?expand=posts",
        "/users/42/posts/7",
        "/status",
    ] {
        let response = client
            .get(format!("{}{path}", mock.base_url))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK, "{path}");
        let body: serde_json::Value = response.json().await.unwrap();
        assert_eq!(body["marker"], "imported", "{path}");
    }
    for path in ["/users/42/extra", "/status/extra"] {
        let response = client
            .get(format!("{}{path}", mock.base_url))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND, "{path}");
    }
    let response = client
        .post(format!("{}/users/42", mock.base_url))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
    let response = client
        .get(format!("{}/journal?limit=100", admin.base_url))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let journal: serde_json::Value = response.json().await.unwrap();
    let events = journal["events"].as_array().unwrap();
    assert_eq!(events.len(), 7);
    assert_eq!(
        events
            .iter()
            .filter(|event| event["wasMatched"] == true)
            .count(),
        4
    );
}
