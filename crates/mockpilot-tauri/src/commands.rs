use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{AppHandle, State};
use tokio::sync::Mutex;

use crate::project::{Project, ProjectManager};
use crate::ServerState;

#[derive(Serialize)]
pub struct ServerInfo {
    pub running: bool,
    pub mock_port: u16,
    pub admin_port: u16,
    pub version: String,
}

#[tauri::command]
pub async fn start_server(
    state: State<'_, Arc<Mutex<ServerState>>>,
    mock_port: Option<u16>,
    admin_port: Option<u16>,
) -> Result<ServerInfo, String> {
    let mut s = state.lock().await;
    if s.running {
        return Err("Server is already running".to_string());
    }

    let mp = mock_port.unwrap_or(s.mock_port);
    let ap = admin_port.unwrap_or(s.admin_port);

    // Spawn the server and wait for it to actually bind both listeners before
    // marking it running (MP-038). The server signals readiness via `ready`
    // once both ports are bound, or an error if binding fails.
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let cfg = mockpilot_core::config::MockPilotConfig::default();
        if let Err(e) =
            mockpilot_server::start_server_with_ready(mp, ap, cfg, ready_tx).await
        {
            tracing::error!("Server error: {}", e);
        }
    });

    match ready_rx.await {
        Ok(Ok(())) => {}
        Ok(Err(msg)) => return Err(msg),
        Err(_) => return Err("Server task exited before signaling readiness".to_string()),
    }

    s.mock_port = mp;
    s.admin_port = ap;
    s.running = true;

    Ok(ServerInfo {
        running: true,
        mock_port: mp,
        admin_port: ap,
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

#[tauri::command]
pub async fn stop_server(
    state: State<'_, Arc<Mutex<ServerState>>>,
) -> Result<(), String> {
    let mut s = state.lock().await;
    s.running = false;
    // Note: actual graceful shutdown would need a shutdown signal channel
    Ok(())
}

#[tauri::command]
pub async fn get_status(
    state: State<'_, Arc<Mutex<ServerState>>>,
) -> Result<ServerInfo, String> {
    let s = state.lock().await;
    Ok(ServerInfo {
        running: s.running,
        mock_port: s.mock_port,
        admin_port: s.admin_port,
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

#[tauri::command]
pub async fn get_server_info() -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({
        "name": "MockPilot",
        "version": env!("CARGO_PKG_VERSION"),
        "description": "Next-generation API mock server"
    }))
}

pub async fn auto_start_server(_handle: AppHandle) -> Result<(), String> {
    // Auto-start with default ports
    tokio::spawn(async {
        if let Err(e) = mockpilot_server::start_server(8080, 8081).await {
            tracing::error!("Auto-start server error: {}", e);
        }
    });
    Ok(())
}

// --- Project management commands ---

#[tauri::command]
pub async fn list_projects(
    pm: State<'_, Arc<Mutex<ProjectManager>>>,
) -> Result<Vec<Project>, String> {
    let pm = pm.lock().await;
    Ok(pm.list_projects())
}

#[tauri::command]
pub async fn create_project(
    pm: State<'_, Arc<Mutex<ProjectManager>>>,
    name: String,
    description: Option<String>,
) -> Result<Project, String> {
    let pm = pm.lock().await;
    pm.create_project(&name, description.as_deref())
}

#[tauri::command]
pub async fn delete_project(
    pm: State<'_, Arc<Mutex<ProjectManager>>>,
    name: String,
) -> Result<(), String> {
    let pm = pm.lock().await;
    pm.delete_project(&name)
}

#[tauri::command]
pub async fn switch_project(
    pm: State<'_, Arc<Mutex<ProjectManager>>>,
    server_state: State<'_, Arc<Mutex<ServerState>>>,
    name: String,
) -> Result<ServerInfo, String> {
    let mut pm = pm.lock().await;
    let mut ss = server_state.lock().await;

    pm.set_active(&name);
    let db_path = pm.get_project_db_path(&name);
    ss.db_path = Some(db_path.to_string_lossy().to_string());

    Ok(ServerInfo {
        running: ss.running,
        mock_port: ss.mock_port,
        admin_port: ss.admin_port,
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}
