use anyhow::Result;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("mockpilot=info".parse()?))
        .init();

    let config = mockpilot_core::config::MockPilotConfig::load(None, Default::default())?;
    mockpilot_server::start_server_with_config(config.server.port, config.server.admin_port, config)
        .await
}
