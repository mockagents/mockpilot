use anyhow::Result;
use mockpilot_core::config::MockPilotConfig;

pub async fn run(port: u16, admin_port: u16, bind: String, admin_bind: String) -> Result<()> {
    tracing::info!(
        r#"
  __  __            _    ____  _ _       _
 |  \/  | ___   ___| | _|  _ \(_) | ___ | |_
 | |\/| |/ _ \ / __| |/ / |_) | | |/ _ \| __|
 | |  | | (_) | (__|   <|  __/| | | (_) | |_
 |_|  |_|\___/ \___|_|\_\_|   |_|_|\___/ \__|
"#
    );

    let mut config = MockPilotConfig::default();
    config.server.port = port;
    config.server.admin_port = admin_port;
    config.server.bind = bind;
    config.server.admin_bind = admin_bind;

    mockpilot_server::server::start_server_with_config(port, admin_port, config).await
}
