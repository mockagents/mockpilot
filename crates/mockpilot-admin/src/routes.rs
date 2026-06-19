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

/// Auth middleware: when an admin API key is configured, require it on every
/// request except `/health` and `/version` (so healthchecks keep working).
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
    let provided = req
        .headers()
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .or_else(|| {
            req.headers()
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer "))
        });
    match provided {
        Some(p) if p == expected => Ok(next.run(req).await),
        _ => Err(axum::http::StatusCode::UNAUTHORIZED),
    }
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
        .route("/journal/{id}", get(handlers::journal::get_event))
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
        .route(
            "/recording/stop",
            post(handlers::recording::stop_recording),
        )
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
        .route(
            "/grpc/stubs/{id}",
            get(handlers::grpc_stubs::get_grpc_stub),
        )
        .route(
            "/grpc/stubs/{id}",
            put(handlers::grpc_stubs::update_grpc_stub),
        )
        .route(
            "/grpc/stubs/{id}",
            delete(handlers::grpc_stubs::delete_grpc_stub),
        )
        // GraphQL stubs
        .route("/graphql/stubs", get(handlers::graphql_stubs::list_graphql_stubs))
        .route("/graphql/stubs", post(handlers::graphql_stubs::create_graphql_stub))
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
        .route("/__admin/ui/{*path}", get(handlers::ui::serve_ui_assets))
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
