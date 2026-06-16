#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;
use tokio::sync::Mutex;

mod commands;
mod project;
mod tray;

struct ServerState {
    running: bool,
    mock_port: u16,
    admin_port: u16,
    db_path: Option<String>,
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(Arc::new(Mutex::new(ServerState {
            running: false,
            mock_port: 8080,
            admin_port: 8081,
            db_path: None,
        })))
        .manage(Arc::new(Mutex::new(project::ProjectManager::new())))
        .invoke_handler(tauri::generate_handler![
            commands::start_server,
            commands::stop_server,
            commands::get_status,
            commands::get_server_info,
            commands::list_projects,
            commands::create_project,
            commands::delete_project,
            commands::switch_project,
        ])
        .setup(|app| {
            tray::setup_tray(app)?;
            // Auto-start server on launch
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let _ = commands::auto_start_server(handle).await;
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
