use async_trait::async_trait;
use mockpilot_core::matching::MatchResult;
use serde_json::Value;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum PluginError {
    #[error("Plugin error: {0}")]
    General(String),
}

/// Single unified plugin trait — replaces WireMock's 13+ extension types.
/// A plugin registers only the hooks it needs; unused hooks are no-ops.
#[async_trait]
pub trait Plugin: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn version(&self) -> &str;

    /// Called when the server starts
    async fn on_start(&self) -> Result<(), PluginError> {
        Ok(())
    }

    /// Called when the server stops
    async fn on_stop(&self) -> Result<(), PluginError> {
        Ok(())
    }

    /// Custom request matching logic.
    /// Return Some(MatchResult) to override default matching, None to skip.
    async fn match_request(
        &self,
        _request: &Value,
        _params: &Value,
    ) -> Option<MatchResult> {
        None
    }
}
