use anyhow::Result;
use axum::extract::{FromRequestParts, State};
use axum::response::IntoResponse;
use axum::routing::any;
use axum::Router;
use mockpilot_admin::routes::{admin_router, AdminState};
use mockpilot_core::config::{MockPilotConfig, StorageBackend};
use mockpilot_core::matching::StubRouter;
use mockpilot_core::recording::RecordingState;
use mockpilot_core::template::TemplateEngine;
use mockpilot_protocol::http::handler::{AppState, HttpHandler};
use mockpilot_protocol::websocket::WebSocketHandler;
use mockpilot_storage::memory::create_memory_storage;
use mockpilot_storage::traits::Storage;
use std::sync::Arc;
use tokio::sync::RwLock;

pub async fn start_server(mock_port: u16, admin_port: u16) -> Result<()> {
    run(mock_port, admin_port, MockPilotConfig::default(), None).await
}

pub async fn start_server_with_config(
    mock_port: u16,
    admin_port: u16,
    config: MockPilotConfig,
) -> Result<()> {
    run(mock_port, admin_port, config, None).await
}

/// Like [`start_server_with_config`] but signals readiness through `ready` once
/// BOTH listeners are bound (`Ok`) — or once binding fails (`Err`) — *before*
/// serving begins. Lets a supervisor (e.g. the Tauri desktop app) know the
/// server is actually up rather than racing on a flag (MP-038).
pub async fn start_server_with_ready(
    mock_port: u16,
    admin_port: u16,
    config: MockPilotConfig,
    ready: tokio::sync::oneshot::Sender<std::result::Result<(), String>>,
) -> Result<()> {
    run(mock_port, admin_port, config, Some(ready)).await
}

async fn run(
    mock_port: u16,
    admin_port: u16,
    config: MockPilotConfig,
    ready: Option<tokio::sync::oneshot::Sender<std::result::Result<(), String>>>,
) -> Result<()> {
    config.validate()?;
    // Create storage based on config
    let storage = match config.storage.backend {
        StorageBackend::Sqlite => {
            tracing::info!("Using SQLite storage at: {}", config.storage.path);
            Arc::new(
                mockpilot_storage::sqlite::create_sqlite_storage(&config.storage.path)
                    .map_err(|e| anyhow::anyhow!("Failed to create SQLite storage: {}", e))?,
            )
        }
        StorageBackend::Memory => {
            tracing::info!("Using in-memory storage");
            Arc::new(create_memory_storage())
        }
        StorageBackend::Postgres => {
            #[cfg(feature = "postgres")]
            {
                let url = config
                    .storage
                    .postgres_url
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("PostgreSQL URL is required"))?;
                tracing::info!("Using PostgreSQL storage");
                Arc::new(
                    mockpilot_storage::postgres::create_postgres_storage(url)
                        .await
                        .map_err(|_| {
                            anyhow::anyhow!("Failed to create PostgreSQL storage; check connection settings and database availability")
                        })?,
                )
            }
            #[cfg(not(feature = "postgres"))]
            {
                anyhow::bail!(
                    "PostgreSQL support is not compiled in; rebuild with --features postgres"
                );
            }
        }
    };

    // Load existing stubs into router
    let mut router = StubRouter::new();
    let stubs = storage.stubs.get_all().await.map_err(|_| {
        anyhow::anyhow!("Failed to load stored stubs; check database integrity and permissions")
    })?;
    tracing::info!("Loaded {} existing stubs", stubs.len());
    router.rebuild(&stubs);
    let router = Arc::new(RwLock::new(router));

    tracing::info!("MockPilot v{}", env!("CARGO_PKG_VERSION"));

    // Shared recording state between mock and admin servers
    let recording_state = Arc::new(RwLock::new(RecordingState::stopped()));
    // Build the recording processor from config rather than hardcoded defaults
    // (MP-036).
    let recording_processor = Arc::new(RwLock::new(
        mockpilot_core::recording::RecordingProcessor::new(
            config.recording.sensitive_headers.clone(),
            config.recording.auto_deduplicate,
        ),
    ));

    let mock_bind = config.server.bind.clone();
    let admin_bind = config.server.admin_bind.clone();
    let admin_api_key = config.server.admin_api_key.clone();
    let admin_allowed_origins = config.server.admin_allowed_origins.clone();

    // HTTP client for the recording proxy, with timeouts so an unreachable or
    // hanging target can't block proxied requests (and the locks they hold)
    // indefinitely.
    let http_client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(
            config.recording.proxy_connect_timeout_secs,
        ))
        .timeout(std::time::Duration::from_secs(
            config.recording.proxy_timeout_secs,
        ))
        .build()
        .map_err(|_| anyhow::anyhow!("Failed to initialize recording proxy HTTP client"))?;

    // Build both apps, then bind BOTH listeners before serving so we can signal
    // readiness accurately (a port-in-use failure surfaces as an error, not a
    // half-started server) — MP-038.
    let mock_app = build_mock_app(
        storage.clone(),
        router.clone(),
        recording_state.clone(),
        recording_processor.clone(),
        http_client,
        config.journal.max_entries,
    );
    let admin_app = build_admin_app(
        storage.clone(),
        router.clone(),
        recording_state.clone(),
        recording_processor.clone(),
        admin_api_key,
        admin_allowed_origins,
    );

    let mock_listener =
        match tokio::net::TcpListener::bind(format!("{}:{}", mock_bind, mock_port)).await {
            Ok(l) => l,
            Err(e) => {
                let msg = format!(
                    "Failed to bind mock server {}:{}: {}",
                    mock_bind, mock_port, e
                );
                if let Some(tx) = ready {
                    let _ = tx.send(Err(msg.clone()));
                }
                return Err(anyhow::anyhow!(msg));
            }
        };
    let admin_listener =
        match tokio::net::TcpListener::bind(format!("{}:{}", admin_bind, admin_port)).await {
            Ok(l) => l,
            Err(e) => {
                let msg = format!(
                    "Failed to bind admin server {}:{}: {}",
                    admin_bind, admin_port, e
                );
                if let Some(tx) = ready {
                    let _ = tx.send(Err(msg.clone()));
                }
                return Err(anyhow::anyhow!(msg));
            }
        };

    // Both listeners are bound — the server is ready to accept connections.
    if let Some(tx) = ready {
        let _ = tx.send(Ok(()));
    }

    tracing::info!("Mock server listening on {}:{}", mock_bind, mock_port);
    tracing::info!("Admin API listening on {}:{}", admin_bind, admin_port);

    tokio::try_join!(
        async {
            axum::serve(mock_listener, mock_app)
                .await
                .map_err(anyhow::Error::from)
        },
        async {
            axum::serve(admin_listener, admin_app)
                .await
                .map_err(anyhow::Error::from)
        },
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_mock_app(
    storage: Arc<Storage>,
    router: Arc<RwLock<StubRouter>>,
    recording_state: Arc<RwLock<RecordingState>>,
    recording_processor: Arc<RwLock<mockpilot_core::recording::RecordingProcessor>>,
    http_client: reqwest::Client,
    journal_max_entries: u64,
) -> Router {
    let template_engine = Arc::new(TemplateEngine::new());
    let state = Arc::new(AppState {
        storage,
        router,
        template_engine,
        recording_state,
        recording_processor,
        http_client,
        journal_max_entries,
    });

    Router::new()
        .fallback(any(mock_request_handler))
        .with_state(state)
}

/// Unified mock handler that checks for WebSocket upgrades first,
/// then falls through to the HTTP stub handler.
///
/// Uses `axum::extract::Request` to avoid the limitation where
/// both `WebSocketUpgrade` and `Bytes` consume the request body.
async fn mock_request_handler(
    State(state): State<Arc<AppState>>,
    req: axum::extract::Request,
) -> axum::response::Response {
    // Check if this is a WebSocket upgrade request
    let is_ws = req
        .headers()
        .get("upgrade")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.eq_ignore_ascii_case("websocket"))
        .unwrap_or(false);

    if is_ws {
        let uri = req.uri().clone();
        let (mut parts, _body) = req.into_parts();

        // Try to extract WebSocketUpgrade from the request parts
        match axum::extract::ws::WebSocketUpgrade::from_request_parts(&mut parts, &state).await {
            Ok(ws) => {
                if let Some(response) =
                    WebSocketHandler::try_handle(ws, state.storage.clone(), &uri).await
                {
                    return response;
                }
                return axum::http::StatusCode::NOT_FOUND.into_response();
            }
            Err(_) => {
                return axum::http::StatusCode::BAD_REQUEST.into_response();
            }
        }
    }

    // Not a WebSocket request — decompose and forward to HTTP handler
    let (parts, body) = req.into_parts();
    let body_bytes = match axum::body::to_bytes(body, 10 * 1024 * 1024).await {
        Ok(bytes) => bytes,
        // Body exceeded the 10 MiB limit or the connection dropped mid-body.
        // Returning an empty body here would silently break body matching, so
        // surface it explicitly instead.
        Err(_) => return axum::http::StatusCode::PAYLOAD_TOO_LARGE.into_response(),
    };

    HttpHandler::handle_request(
        State(state),
        parts.method,
        parts.uri,
        parts.headers,
        body_bytes,
    )
    .await
    .into_response()
}

#[allow(clippy::too_many_arguments)]
fn build_admin_app(
    storage: Arc<Storage>,
    router: Arc<RwLock<StubRouter>>,
    recording_state: Arc<RwLock<RecordingState>>,
    recording_processor: Arc<RwLock<mockpilot_core::recording::RecordingProcessor>>,
    admin_api_key: Option<String>,
    admin_allowed_origins: Vec<String>,
) -> Router {
    // Event bus for the admin WebSocket. Capacity 256: if a client falls more
    // than 256 events behind, it gets a `{"type":"lagged","missed":N}` notice
    // (see ws_handler) rather than silently missing events.
    let (event_tx, _) = tokio::sync::broadcast::channel::<String>(256);
    let plugin_registry = Arc::new(RwLock::new(mockpilot_plugin::PluginRegistry::new(
        "plugins",
    )));
    let state = Arc::new(AdminState {
        storage,
        router,
        recording_state,
        recording_processor,
        admin_api_key,
        admin_allowed_origins,
        event_tx,
        plugin_registry,
    });
    admin_router(state)
}
