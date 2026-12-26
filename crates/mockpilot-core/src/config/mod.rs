use serde::{Deserialize, Serialize};

mod runtime;
pub use runtime::{ConfigError, ConfigOverrides};

/// MockPilot configuration — deliberately kept simple (<20 options).
/// Contrast with WireMock's 60+ options and 880-line config builder.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MockPilotConfig {
    pub server: ServerConfig,
    pub tls: TlsConfig,
    pub storage: StorageConfig,
    pub journal: JournalConfig,
    pub recording: RecordingConfig,
    pub ui: UiConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub port: u16,
    pub admin_port: u16,
    /// Bind address for the mock server. Defaults to `0.0.0.0` so mocks are
    /// reachable from other hosts/containers.
    pub bind: String,
    /// Bind address for the admin API. Defaults to `127.0.0.1` — the admin API
    /// can create/delete stubs, start recordings (SSRF surface), read the
    /// journal, and reset all state, so it must not be exposed beyond localhost
    /// by default. Override with care.
    pub admin_bind: String,
    /// Optional shared secret for the admin API. When set, every admin request
    /// (except `/health` and `/version`) must present it via `X-API-Key` or
    /// `Authorization: Bearer <key>`. `None` (default) leaves the API open —
    /// rely on `admin_bind = 127.0.0.1` in that case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_api_key: Option<String>,
    /// Allowed CORS origins for the admin API. Empty (default) = permissive
    /// (any origin), convenient for local dev. Set explicit origins to restrict
    /// cross-origin browser access when the admin API is exposed.
    #[serde(default)]
    pub admin_allowed_origins: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TlsConfig {
    pub enabled: bool,
    pub cert: Option<String>,
    pub key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StorageConfig {
    pub backend: StorageBackend,
    pub path: String,
    pub postgres_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StorageBackend {
    Sqlite,
    Postgres,
    Memory,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct JournalConfig {
    pub enabled: bool,
    pub max_entries: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RecordingConfig {
    pub sensitive_headers: Vec<String>,
    pub auto_deduplicate: bool,
    /// Connect timeout (seconds) for the recording proxy HTTP client.
    pub proxy_connect_timeout_secs: u64,
    /// Overall request timeout (seconds) for the recording proxy HTTP client.
    /// Prevents a slow/black-hole target from hanging proxied requests forever.
    pub proxy_timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    pub enabled: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: 8080,
            admin_port: 8081,
            bind: "0.0.0.0".to_string(),
            admin_bind: "127.0.0.1".to_string(),
            admin_api_key: None,
            admin_allowed_origins: Vec::new(),
        }
    }
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            backend: StorageBackend::Sqlite,
            path: "mockpilot.db".to_string(),
            postgres_url: None,
        }
    }
}

impl Default for JournalConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_entries: 10_000,
        }
    }
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            sensitive_headers: vec![
                "Authorization".to_string(),
                "X-API-Key".to_string(),
                "Cookie".to_string(),
            ],
            auto_deduplicate: true,
            proxy_connect_timeout_secs: 5,
            proxy_timeout_secs: 30,
        }
    }
}

impl Default for UiConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_values() {
        let config = MockPilotConfig::default();
        assert_eq!(config.server.port, 8080);
        assert_eq!(config.server.admin_port, 8081);
        assert_eq!(config.server.bind, "0.0.0.0");
        assert_eq!(config.server.admin_bind, "127.0.0.1");
        assert!(config.journal.enabled);
        assert_eq!(config.journal.max_entries, 10_000);
        assert!(config.ui.enabled);
        assert!(!config.tls.enabled);
    }

    #[test]
    fn test_storage_config_defaults() {
        let config = StorageConfig::default();
        assert_eq!(config.path, "mockpilot.db");
        assert!(config.postgres_url.is_none());
        // Verify backend is Sqlite by serializing
        let json = serde_json::to_string(&config.backend).unwrap();
        assert_eq!(json, "\"sqlite\"");
    }

    #[test]
    fn test_recording_config_defaults() {
        let config = RecordingConfig::default();
        assert!(config.auto_deduplicate);
        assert!(config
            .sensitive_headers
            .contains(&"Authorization".to_string()));
        assert!(config.sensitive_headers.contains(&"X-API-Key".to_string()));
        assert!(config.sensitive_headers.contains(&"Cookie".to_string()));
    }

    #[test]
    fn test_config_json_roundtrip() {
        let config = MockPilotConfig::default();
        let json = serde_json::to_string(&config).unwrap();
        let deserialized: MockPilotConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.server.port, config.server.port);
        assert_eq!(deserialized.server.admin_port, config.server.admin_port);
    }
}
