use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, post, put};
use axum::Router;
use mockpilot_core::matching::StubRouter;
use mockpilot_core::recording::{RecordingProcessor, RecordingState};
use mockpilot_plugin::PluginRegistry;
use mockpilot_storage::traits::Storage;
use std::sync::Arc;
use tokio::sync::RwLock;
use tower_http::cors::{Any, CorsLayer};

use crate::handlers;

/// Build the admin CORS layer: permissive when no origins are configured
/// (local-dev default), otherwise restricted to the given origins.
fn build_cors(allowed_origins: &[String]) -> CorsLayer {
    if allowed_origins.is_empty() {
        return CorsLayer::permissive();
    }
    let origins: Vec<axum::http::HeaderValue> = allowed_origins
        .iter()
        .filter_map(|o| o.parse().ok())
        .collect();
    CorsLayer::new()
        .allow_origin(origins)
        .allow_methods(Any)
        .allow_headers(Any)
}

/// Shared state for admin API handlers.
pub struct AdminState {
    pub storage: Arc<Storage>,
    pub router: Arc<RwLock<StubRouter>>,
    pub recording_state: Arc<RwLock<RecordingState>>,
    pub recording_processor: Arc<RwLock<RecordingProcessor>>,
    pub event_tx: tokio::sync::broadcast::Sender<String>,
    pub plugin_registry: Arc<RwLock<PluginRegistry>>,
    /// Optional admin API key; when set, requests must authenticate (see
    /// `require_api_key`).
    pub admin_api_key: Option<String>,
    /// Allowed CORS origins; empty = permissive (any origin).
    pub admin_allowed_origins: Vec<String>,
}

/// Read header credentials without copying them into URLs or diagnostics.
pub(crate) fn provided_api_key(headers: &axum::http::HeaderMap) -> Option<&str> {
    headers
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .or_else(|| {
            headers
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer "))
        })
}

/// The static UI shell is public so users can enter their key. API access still
/// requires header auth. Browser WebSockets authenticate before subscribing.
async fn require_api_key(
    axum::extract::State(state): axum::extract::State<Arc<AdminState>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, axum::http::StatusCode> {
    let Some(expected) = state.admin_api_key.as_deref() else {
        return Ok(next.run(req).await); // auth disabled
    };
    let path = req.uri().path();
    if path == "/health" || path == "/version" {
        return Ok(next.run(req).await);
    }
    let read_only =
        req.method() == axum::http::Method::GET || req.method() == axum::http::Method::HEAD;
    if read_only && (path == "/__admin/ui" || path.starts_with("/__admin/ui/")) {
        return Ok(next.run(req).await);
    }
    if req.method() == axum::http::Method::GET
        && path == "/ws"
        && req
            .headers()
            .get(axum::http::header::UPGRADE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
    {
        // WebSocketUpgrade validates the remaining upgrade headers. The socket
        // handler then enforces the credential before forwarding any event.
        return Ok(next.run(req).await);
    }
    let provided = provided_api_key(req.headers());
    match provided {
        Some(p) if p == expected => Ok(next.run(req).await),
        _ => Err(axum::http::StatusCode::UNAUTHORIZED),
    }
}

/// The reset boundary is shared by both listeners. Serialize admin mutations
/// (including recording start/stop) against mock requests and other mutations;
/// reads cannot observe a half-cleared state. Once admitted, finish the
/// operation even if its HTTP client disconnects: SQLite blocking tasks cannot
/// be cancelled by dropping their async waiter.
async fn isolate_request(
    axum::extract::State(state): axum::extract::State<Arc<AdminState>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::extract::FromRequest;
    use axum::http::Method;
    use axum::response::IntoResponse;

    // Health, UI assets and the read-only admin event socket need no storage.
    let path = req.uri().path();
    if matches!(path, "/health" | "/version" | "/ws")
        || path == "/__admin/ui"
        || path.starts_with("/__admin/ui/")
    {
        return next.run(req).await;
    }
    // Buffer JSON-bearing requests with the existing Axum limit before
    // admission. A client slowly uploading a body must not hold the gate
    // and prevent reset (or all mock traffic) from making progress.
    let req = if matches!(*req.method(), Method::POST | Method::PUT | Method::PATCH) {
        let (parts, body) = req.into_parts();
        let mut body_request = axum::extract::Request::new(body);
        *body_request.extensions_mut() = parts.extensions.clone();
        let bytes = match axum::body::Bytes::from_request(body_request, &state).await {
            Ok(bytes) => bytes,
            Err(error) => return error.into_response(),
        };
        axum::extract::Request::from_parts(parts, axum::body::Body::from(bytes))
    } else {
        req
    };
    let gate = state.storage.isolation.gate.clone();
    let result = if matches!(*req.method(), Method::GET | Method::HEAD) {
        let guard = gate.read_owned().await;
        tokio::spawn(async move {
            let _guard = guard;
            next.run(req).await
        })
        .await
    } else {
        let guard = gate.write_owned().await;
        tokio::spawn(async move {
            let _guard = guard;
            next.run(req).await
        })
        .await
    };
    result.unwrap_or_else(|error| {
        tracing::error!("Admin request task failed: {error}");
        crate::error::ApiError::internal().into_response()
    })
}

/// Build the admin API router with all endpoints.
pub fn admin_router(state: Arc<AdminState>) -> Router {
    Router::new()
        // Stub CRUD
        .route("/stubs", get(handlers::stubs::list_stubs))
        .route("/stubs", post(handlers::stubs::create_stub))
        .route("/stubs/{id}", get(handlers::stubs::get_stub))
        .route("/stubs/{id}", put(handlers::stubs::update_stub))
        .route("/stubs/{id}", delete(handlers::stubs::delete_stub))
        .route("/stubs/batch", post(handlers::stubs::create_batch))
        .route("/stubs/batch/delete", post(handlers::stubs::delete_batch))
        // Request journal
        .route("/journal", get(handlers::journal::get_journal))
        .route("/journal", delete(handlers::journal::clear_journal))
        .route("/journal/count", get(handlers::journal::count_journal))
        .route(
            "/journal/summary",
            get(handlers::journal_summary::get_summary),
        )
        .route("/journal/{id}", get(handlers::journal::get_event))
        .route(
            "/journal/{id}/near-misses",
            get(handlers::journal::get_event_near_misses),
        )
        // Scenarios
        .route("/scenarios", get(handlers::scenarios::list_scenarios))
        .route(
            "/scenarios/reset",
            post(handlers::scenarios::reset_all_scenarios),
        )
        .route(
            "/scenarios/{name}/reset",
            post(handlers::scenarios::reset_scenario),
        )
        // Recording
        .route(
            "/recording/start",
            post(handlers::recording::start_recording),
        )
        .route("/recording/stop", post(handlers::recording::stop_recording))
        .route(
            "/recording/status",
            get(handlers::recording::recording_status),
        )
        // Contracts
        .route("/contracts", post(handlers::contracts::create_contract))
        .route("/contracts", get(handlers::contracts::list_contracts))
        .route("/contracts/{id}", get(handlers::contracts::get_contract))
        .route(
            "/contracts/{id}/validate",
            post(handlers::contracts::validate_contract),
        )
        .route(
            "/contracts/{id}",
            delete(handlers::contracts::delete_contract),
        )
        // SSE stubs
        .route("/sse/stubs", get(handlers::sse_stubs::list_sse_stubs))
        .route("/sse/stubs", post(handlers::sse_stubs::create_sse_stub))
        .route("/sse/stubs/{id}", get(handlers::sse_stubs::get_sse_stub))
        .route(
            "/sse/stubs/{id}",
            delete(handlers::sse_stubs::delete_sse_stub),
        )
        // WebSocket stubs
        .route(
            "/websocket/stubs",
            get(handlers::websocket_stubs::list_websocket_stubs),
        )
        .route(
            "/websocket/stubs",
            post(handlers::websocket_stubs::create_websocket_stub),
        )
        .route(
            "/websocket/stubs/{id}",
            get(handlers::websocket_stubs::get_websocket_stub),
        )
        .route(
            "/websocket/stubs/{id}",
            put(handlers::websocket_stubs::update_websocket_stub),
        )
        .route(
            "/websocket/stubs/{id}",
            delete(handlers::websocket_stubs::delete_websocket_stub),
        )
        // gRPC stubs
        .route("/grpc/stubs", get(handlers::grpc_stubs::list_grpc_stubs))
        .route("/grpc/stubs", post(handlers::grpc_stubs::create_grpc_stub))
        .route("/grpc/stubs/{id}", get(handlers::grpc_stubs::get_grpc_stub))
        .route(
            "/grpc/stubs/{id}",
            put(handlers::grpc_stubs::update_grpc_stub),
        )
        .route(
            "/grpc/stubs/{id}",
            delete(handlers::grpc_stubs::delete_grpc_stub),
        )
        // GraphQL stubs
        .route(
            "/graphql/stubs",
            get(handlers::graphql_stubs::list_graphql_stubs),
        )
        .route(
            "/graphql/stubs",
            post(handlers::graphql_stubs::create_graphql_stub),
        )
        .route(
            "/graphql/stubs/{id}",
            delete(handlers::graphql_stubs::delete_graphql_stub),
        )
        // Plugins
        .route("/plugins", get(handlers::plugins::list_plugins))
        .route("/plugins/reload", post(handlers::plugins::reload_plugins))
        // Near-misses
        .route("/near-misses", get(handlers::journal::get_near_misses))
        // OpenAPI import
        .route("/openapi/import", post(handlers::openapi::import_openapi))
        // System
        .route("/health", get(handlers::system::health))
        .route("/version", get(handlers::system::version))
        .route("/reset", post(handlers::system::reset_all))
        // WebSocket event bus
        .route("/ws", get(crate::websocket::ws_handler))
        // Embedded UI
        .route("/__admin/ui", get(handlers::ui::serve_ui_index))
        .route("/__admin/ui/", get(handlers::ui::serve_ui_index))
        .route("/__admin/ui/{*path}", get(handlers::ui::serve_ui_assets))
        // Authenticate and apply the body limit before entering the gate.
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            isolate_request,
        ))
        // Cap request bodies (e.g. /stubs/batch, /openapi/import) so a huge
        // payload can't exhaust process memory. 16 MiB covers large specs.
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        // Optional API-key auth (no-op when no key configured).
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_api_key,
        ))
        .layer(build_cors(&state.admin_allowed_origins))
        .with_state(state)
}

#[cfg(test)]
pub(crate) mod auth_tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;
    pub(crate) fn state(key: Option<&str>) -> Arc<AdminState> {
        let (event_tx, _) = tokio::sync::broadcast::channel(16);
        Arc::new(AdminState {
            storage: Arc::new(mockpilot_storage::memory::create_memory_storage()),
            router: Arc::new(RwLock::new(StubRouter::new())),
            recording_state: Arc::new(RwLock::new(RecordingState::stopped())),
            recording_processor: Arc::new(RwLock::new(RecordingProcessor::new(vec![], true))),
            event_tx,
            plugin_registry: Arc::new(RwLock::new(PluginRegistry::new("plugins"))),
            admin_api_key: key.map(str::to_owned),
            admin_allowed_origins: vec![],
        })
    }
    #[tokio::test]
    async fn public_shell_does_not_expose_protected_api() {
        let app = admin_router(state(Some("test-key")));
        for path in [
            "/health",
            "/version",
            "/__admin/ui",
            "/__admin/ui/",
            "/__admin/ui/stubs",
        ] {
            let response = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_ne!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
        }
        for (method, path) in [
            ("GET", "/stubs"),
            ("GET", "/journal"),
            ("GET", "/journal/summary"),
            (
                "GET",
                "/journal/00000000-0000-0000-0000-000000000000/near-misses",
            ),
            ("GET", "/ws"),
            ("GET", "/__admin/uievil"),
            ("POST", "/reset?confirm=true"),
            ("POST", "/__admin/ui"),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(path)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                StatusCode::UNAUTHORIZED,
                "{method} {path}"
            );
        }
        for (name, value) in [
            ("X-API-Key", "test-key"),
            ("Authorization", "Bearer test-key"),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri("/stubs")
                        .header(name, value)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }
    }
}
