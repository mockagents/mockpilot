//! Integration tests exercising the full request lifecycle through HttpHandler.
//!
//! These tests span multiple crates: mockpilot-core (matching, stubs, templates,
//! scenarios), mockpilot-storage (in-memory backend), and mockpilot-protocol
//! (HTTP handler).

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::to_bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use tokio::sync::RwLock;

use mockpilot_core::matching::{HttpMethod, RequestPattern, StubRouter, UrlPattern};
use mockpilot_core::recording::{RecordingProcessor, RecordingState};
use mockpilot_core::stub::{ResponseBody, ResponseDefinition, ScenarioRef, StubMapping};
use mockpilot_core::template::TemplateEngine;
use mockpilot_protocol::http::handler::{AppState, HttpHandler};
use mockpilot_storage::memory::create_memory_storage;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn make_request_pattern(method: Option<HttpMethod>, url: UrlPattern) -> RequestPattern {
    RequestPattern {
        method,
        url,
        headers: HashMap::new(),
        query_params: HashMap::new(),
        cookies: HashMap::new(),
        body_patterns: vec![],
        path_params: HashMap::new(),
    }
}

fn create_test_state() -> Arc<AppState> {
    Arc::new(AppState {
        storage: Arc::new(create_memory_storage()),
        router: Arc::new(RwLock::new(StubRouter::new())),
        template_engine: Arc::new(TemplateEngine::new()),
        recording_state: Arc::new(RwLock::new(RecordingState {
            active: false,
            target_url: String::new(),
            started_at: None,
            interactions_captured: 0,
            url_filters: vec![],
        })),
        recording_processor: Arc::new(RwLock::new(RecordingProcessor::new(vec![], true))),
        http_client: reqwest::Client::new(),
        journal_max_entries: 10_000,
    })
}

async fn insert_stub(state: &Arc<AppState>, stub: &StubMapping) {
    state.storage.stubs.insert(stub).await.unwrap();
    state.router.write().await.add_stub(stub);
}

async fn send_request(
    state: &Arc<AppState>,
    method: Method,
    uri: &str,
    headers: HeaderMap,
    body: &[u8],
) -> axum::http::Response<axum::body::Body> {
    HttpHandler::handle_request(
        State(Arc::clone(state)),
        method,
        uri.parse::<Uri>().unwrap(),
        headers,
        axum::body::Bytes::from(body.to_vec()),
    )
    .await
    .into_response()
}

async fn response_body_string(response: axum::http::Response<axum::body::Body>) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// Full stub lifecycle: create stub, send matching request, verify response
/// and journal entry.
#[tokio::test]
async fn test_full_stub_lifecycle() {
    let state = create_test_state();

    // Create a stub: GET /api/users -> 200 with JSON array
    let request_pattern = make_request_pattern(
        Some(HttpMethod::Get),
        UrlPattern::UrlPath("/api/users".to_string()),
    );
    let json_body = serde_json::json!([{"id": 1, "name": "Alice"}]);
    let mut resp_headers = HashMap::new();
    resp_headers.insert(
        "Content-Type".to_string(),
        vec!["application/json".to_string()],
    );
    let response_def = ResponseDefinition {
        status: 200,
        headers: resp_headers,
        body: Some(ResponseBody::Json(json_body.clone())),
        ..Default::default()
    };
    let stub = StubMapping::new(request_pattern, response_def);
    insert_stub(&state, &stub).await;

    // Send matching request
    let response = send_request(&state, Method::GET, "/api/users", HeaderMap::new(), b"").await;

    // Verify response
    assert_eq!(response.status(), StatusCode::OK);
    let ct = response
        .headers()
        .get("Content-Type")
        .unwrap()
        .to_str()
        .unwrap();
    assert_eq!(ct, "application/json");

    let body = response_body_string(response).await;
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed[0]["id"], 1);
    assert_eq!(parsed[0]["name"], "Alice");

    // Verify journal records the matched request
    let count = state.storage.journal.count().await.unwrap();
    assert_eq!(count, 1);

    let events = state.storage.journal.get_recent(1, 0).await.unwrap();
    assert_eq!(events.len(), 1);
    assert!(
        events[0].was_matched,
        "journal entry should be marked as matched"
    );
}

/// When two stubs match the same URL, the one with lower priority number wins.
#[tokio::test]
async fn test_stub_priority_ordering() {
    let state = create_test_state();

    // Stub A: priority 5 (default), returns "low priority"
    let req_a = make_request_pattern(
        Some(HttpMethod::Get),
        UrlPattern::UrlPath("/api/priority".to_string()),
    );
    let resp_a = ResponseDefinition {
        status: 200,
        body: Some(ResponseBody::Literal("low priority".to_string())),
        ..Default::default()
    };
    let mut stub_a = StubMapping::new(req_a, resp_a);
    stub_a.priority = 5;
    insert_stub(&state, &stub_a).await;

    // Stub B: priority 1 (higher), returns "high priority"
    let req_b = make_request_pattern(
        Some(HttpMethod::Get),
        UrlPattern::UrlPath("/api/priority".to_string()),
    );
    let resp_b = ResponseDefinition {
        status: 200,
        body: Some(ResponseBody::Literal("high priority".to_string())),
        ..Default::default()
    };
    let mut stub_b = StubMapping::new(req_b, resp_b);
    stub_b.priority = 1;
    insert_stub(&state, &stub_b).await;

    // Send request - should match stub B (lower priority number = higher priority)
    let response = send_request(&state, Method::GET, "/api/priority", HeaderMap::new(), b"").await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = response_body_string(response).await;
    assert_eq!(
        body, "high priority",
        "Expected the higher-priority stub (priority=1) to win"
    );
}

/// Scenario state transitions: first request transitions state, second request
/// matches a different stub because the scenario is now in a new state.
#[tokio::test]
async fn test_scenario_state_transitions() {
    let state = create_test_state();

    // Pre-create the scenario so it starts in "Started" state
    let scenario = mockpilot_core::scenario::Scenario::new("order-flow");
    state
        .storage
        .scenarios
        .create_or_update(&scenario)
        .await
        .unwrap();

    // Stub A: requires "Started", transitions to "OrderPlaced"
    let req_a = make_request_pattern(
        Some(HttpMethod::Get),
        UrlPattern::UrlPath("/api/order".to_string()),
    );
    let resp_a = ResponseDefinition {
        status: 201,
        body: Some(ResponseBody::Literal("Order created".to_string())),
        ..Default::default()
    };
    let mut stub_a = StubMapping::new(req_a, resp_a);
    stub_a.priority = 1;
    stub_a.scenario = Some(ScenarioRef {
        name: "order-flow".to_string(),
        required_state: Some("Started".to_string()),
        new_state: Some("OrderPlaced".to_string()),
    });
    insert_stub(&state, &stub_a).await;

    // Stub B: requires "OrderPlaced", no further transition
    let req_b = make_request_pattern(
        Some(HttpMethod::Get),
        UrlPattern::UrlPath("/api/order".to_string()),
    );
    let resp_b = ResponseDefinition {
        status: 200,
        body: Some(ResponseBody::Literal("Order already exists".to_string())),
        ..Default::default()
    };
    let mut stub_b = StubMapping::new(req_b, resp_b);
    stub_b.priority = 1;
    stub_b.scenario = Some(ScenarioRef {
        name: "order-flow".to_string(),
        required_state: Some("OrderPlaced".to_string()),
        new_state: None,
    });
    insert_stub(&state, &stub_b).await;

    // First request: scenario is "Started" -> matches stub A, transitions to "OrderPlaced"
    let resp1 = send_request(&state, Method::GET, "/api/order", HeaderMap::new(), b"").await;
    assert_eq!(resp1.status(), StatusCode::CREATED);
    let body1 = response_body_string(resp1).await;
    assert_eq!(body1, "Order created");

    // Verify scenario transitioned
    let s = state
        .storage
        .scenarios
        .get("order-flow")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(s.current_state, "OrderPlaced");

    // Second request: scenario is "OrderPlaced" -> matches stub B
    let resp2 = send_request(&state, Method::GET, "/api/order", HeaderMap::new(), b"").await;
    assert_eq!(resp2.status(), StatusCode::OK);
    let body2 = response_body_string(resp2).await;
    assert_eq!(body2, "Order already exists");
}

/// Template rendering: response body uses Handlebars template that references
/// request context variables.
#[tokio::test]
async fn test_template_rendering_in_response() {
    let state = create_test_state();

    let request_pattern = make_request_pattern(
        Some(HttpMethod::Post),
        UrlPattern::UrlPath("/api/echo".to_string()),
    );
    let response_def = ResponseDefinition {
        status: 200,
        body: Some(ResponseBody::Template(
            r#"{"method":"{{request.method}}","url":"{{request.url}}"}"#.to_string(),
        )),
        ..Default::default()
    };
    let stub = StubMapping::new(request_pattern, response_def);
    insert_stub(&state, &stub).await;

    let response = send_request(
        &state,
        Method::POST,
        "/api/echo?foo=bar",
        HeaderMap::new(),
        b"hello",
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let body = response_body_string(response).await;
    let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["method"], "POST");
    assert_eq!(parsed["url"], "/api/echo?foo=bar");
}

/// An unmatched request returns 404 and records a journal entry with
/// was_matched=false.
#[tokio::test]
async fn test_unmatched_request_journal() {
    let state = create_test_state();

    // Send request with no stubs configured
    let response = send_request(
        &state,
        Method::GET,
        "/api/nonexistent",
        HeaderMap::new(),
        b"",
    )
    .await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let body = response_body_string(response).await;
    assert!(
        body.contains("No matching stub found"),
        "Expected 404 body with error message, got: {}",
        body
    );

    // Verify journal records unmatched request
    let count = state.storage.journal.count().await.unwrap();
    assert_eq!(count, 1);

    let events = state.storage.journal.get_recent(1, 0).await.unwrap();
    assert_eq!(events.len(), 1);
    assert!(
        !events[0].was_matched,
        "journal entry should be marked as unmatched"
    );
    assert!(events[0].duration_ms.is_some());
    let recorded = events[0].response.as_ref().unwrap();
    assert_eq!(recorded.status, 404);
    assert_eq!(recorded.headers["content-type"], "application/json");
    assert_eq!(recorded.body.as_deref(), Some(body.as_str()));
}

#[tokio::test]
async fn journal_records_response_failures_without_changing_the_mock_fallback() {
    let state = create_test_state();
    let malformed = ResponseDefinition {
        status: 202,
        body: Some(ResponseBody::Template("{{#if private_detail}}".into())),
        ..Default::default()
    };
    let invalid_header = ResponseDefinition {
        status: 201,
        headers: [("x-test".into(), vec!["bad\nheader".into()])].into(),
        ..Default::default()
    };
    for (path, definition, expected_status, expected_body) in [
        (
            "/template",
            malformed,
            202,
            r#"{"error":"internal mock server error"}"#,
        ),
        ("/header", invalid_header, 500, "Internal error"),
    ] {
        let request = make_request_pattern(Some(HttpMethod::Get), UrlPattern::UrlPath(path.into()));
        let stub = StubMapping::new(request, definition);
        insert_stub(&state, &stub).await;
        let response = send_request(&state, Method::GET, path, HeaderMap::new(), b"").await;
        assert_eq!(response.status(), expected_status);
        assert_eq!(response_body_string(response).await, expected_body);
        let events = state.storage.journal.get_recent(1, 0).await.unwrap();
        let event = &events[0];
        assert!(event.was_matched);
        assert_eq!(event.stub_id, Some(stub.id));
        let recorded = event.response.as_ref().unwrap();
        assert_eq!(recorded.status, expected_status);
        assert_eq!(recorded.body.as_deref(), Some(expected_body));
        assert!(recorded.headers.is_empty());
        let reason = event
            .match_result
            .as_ref()
            .unwrap()
            .explanation
            .as_deref()
            .unwrap();
        assert!(reason.starts_with("Response error: "));
        assert!(!reason.contains("private_detail"));
    }
}

#[tokio::test]
async fn journal_records_proxy_response_and_omits_sensitive_headers() {
    let state = create_test_state();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = format!("http://{}", listener.local_addr().unwrap());
    let app = axum::Router::new().route(
        "/example",
        axum::routing::get(|| async {
            (
                StatusCode::ACCEPTED,
                [("set-cookie", "private"), ("x-private", "private")],
                "accepted",
            )
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    *state.recording_state.write().await = RecordingState::new(&target);
    state
        .recording_processor
        .write()
        .await
        .add_sensitive_header("X-Private");
    let mut headers = HeaderMap::new();
    headers.insert("x-private", "private".parse().unwrap());
    let response = send_request(&state, Method::GET, "/example", headers, b"").await;
    server.abort();

    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(response.headers()["set-cookie"], "private");
    assert_eq!(response.headers()["x-private"], "private");
    assert_eq!(response_body_string(response).await, "accepted");
    let events = state.storage.journal.get_recent(10, 0).await.unwrap();
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert!(!event.was_matched);
    assert!(event.duration_ms.is_some());
    assert_eq!(
        event.match_result.as_ref().unwrap().explanation.as_deref(),
        Some("Proxied to recording target")
    );
    let recorded = event.response.as_ref().unwrap();
    assert_eq!(recorded.status, 202);
    assert_eq!(recorded.body.as_deref(), Some("accepted"));
    assert!(!recorded.headers.contains_key("set-cookie"));
    assert!(!recorded.headers.contains_key("x-private"));
    assert!(!event.request.headers.contains_key("x-private"));
}
