use axum::extract::State;
use axum::Json;
use mockpilot_plugin::PluginManifest;
use std::sync::Arc;

use crate::routes::AdminState;

#[derive(serde::Serialize)]
pub struct PluginsListResponse {
    pub discovered: Vec<PluginManifest>,
    pub loaded: Vec<PluginManifest>,
}

/// GET /plugins - list all discovered and loaded plugins
pub async fn list_plugins(
    State(state): State<Arc<AdminState>>,
) -> Json<PluginsListResponse> {
    let registry = state.plugin_registry.read().await;
    let discovered = registry.scan_plugins();
    let loaded = registry.list_loaded().into_iter().cloned().collect();
    Json(PluginsListResponse {
        discovered,
        loaded,
    })
}

#[derive(serde::Serialize)]
pub struct ReloadResponse {
    pub discovered_count: usize,
}

/// POST /plugins/reload - rescan the plugins directory
pub async fn reload_plugins(
    State(state): State<Arc<AdminState>>,
) -> Json<ReloadResponse> {
    let registry = state.plugin_registry.read().await;
    let discovered = registry.scan_plugins();
    Json(ReloadResponse {
        discovered_count: discovered.len(),
    })
}
