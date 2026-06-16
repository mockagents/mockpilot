use anyhow::Result;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("mockpilot=info".parse()?))
        .init();

    mockpilot_server::start_server(8080, 8081).await
}
