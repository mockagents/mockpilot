use anyhow::Result;
use mockpilot_core::config::{ConfigOverrides, MockPilotConfig};
use std::path::Path;

pub async fn run(path: Option<&Path>, overrides: ConfigOverrides) -> Result<()> {
    tracing::info!(
        r#"
  __  __            _    ____  _ _       _
 |  \/  | ___   ___| | _|  _ \(_) | ___ | |_
 | |\/| |/ _ \ / __| |/ / |_) | | |/ _ \| __|
 | |  | | (_) | (__|   <|  __/| | | (_) | |_
 |_|  |_|\___/ \___|_|\_\_|   |_|_|\___/ \__|
"#
    );

    let config = MockPilotConfig::load(path, overrides)?;

    mockpilot_server::server::start_server_with_config(
        config.server.port,
        config.server.admin_port,
        config,
    )
    .await
}
