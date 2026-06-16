use anyhow::Result;

pub async fn run(port: u16, admin_port: u16) -> Result<()> {
    tracing::info!(
        r#"
  __  __            _    ____  _ _       _
 |  \/  | ___   ___| | _|  _ \(_) | ___ | |_
 | |\/| |/ _ \ / __| |/ / |_) | | |/ _ \| __|
 | |  | | (_) | (__|   <|  __/| | | (_) | |_
 |_|  |_|\___/ \___|_|\_\_|   |_|_|\___/ \__|
"#
    );

    mockpilot_server::start_server(port, admin_port).await
}
