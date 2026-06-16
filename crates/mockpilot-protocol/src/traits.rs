use async_trait::async_trait;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ProtocolError {
    #[error("Failed to bind: {0}")]
    BindError(String),
    #[error("Handler error: {0}")]
    HandlerError(String),
}

#[derive(Debug, Clone)]
pub struct ProtocolConfig {
    pub bind_address: String,
    pub port: u16,
    pub tls: Option<TlsConfig>,
}

#[derive(Debug, Clone)]
pub struct TlsConfig {
    pub cert_path: String,
    pub key_path: String,
}

#[derive(Debug, Clone)]
pub struct ConnectionInfo {
    pub protocol: String,
    pub remote_addr: String,
}

/// Unified protocol handler trait.
/// Each protocol (HTTP, WebSocket, gRPC, GraphQL, SSE) implements this.
#[async_trait]
pub trait ProtocolHandler: Send + Sync + 'static {
    fn name(&self) -> &str;
    async fn start(&self, config: &ProtocolConfig) -> Result<(), ProtocolError>;
    async fn stop(&self) -> Result<(), ProtocolError>;
    fn can_handle(&self, info: &ConnectionInfo) -> bool;
}
