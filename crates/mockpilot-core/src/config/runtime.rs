use super::{MockPilotConfig, StorageBackend};
use std::collections::HashMap;
use std::path::Path;

/// Explicit command-line values only. Absent values preserve lower-priority sources.
#[derive(Default)]
pub struct ConfigOverrides {
    pub port: Option<u16>,
    pub admin_port: Option<u16>,
    pub bind: Option<String>,
    pub admin_bind: Option<String>,
    pub admin_api_key: Option<String>,
    pub admin_allowed_origins: Option<Vec<String>>,
    pub storage_backend: Option<StorageBackend>,
    pub storage_path: Option<String>,
    pub postgres_url: Option<String>,
    pub journal_max_entries: Option<u64>,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ConfigError(String);

impl std::str::FromStr for StorageBackend {
    type Err = ConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "sqlite" => Ok(Self::Sqlite),
            "postgres" => Ok(Self::Postgres),
            "memory" => Ok(Self::Memory),
            _ => Err(ConfigError(
                "storage backend must be sqlite, postgres, or memory".into(),
            )),
        }
    }
}

impl MockPilotConfig {
    /// Load defaults < TOML < environment < explicit command-line overrides.
    /// An explicit file must exist; an absent default mockpilot.toml is allowed.
    pub fn load(path: Option<&Path>, overrides: ConfigOverrides) -> Result<Self, ConfigError> {
        let mut env = HashMap::new();
        for (name, value) in std::env::vars_os() {
            let Some(name) = name.to_str().filter(|name| name.starts_with("MOCKPILOT_")) else {
                continue;
            };
            let value = value
                .into_string()
                .map_err(|_| ConfigError(format!("Invalid Unicode in {name}")))?;
            env.insert(name.to_string(), value);
        }
        Self::load_with_env(path, &env, overrides)
    }

    pub fn load_with_env(
        path: Option<&Path>,
        env: &HashMap<String, String>,
        overrides: ConfigOverrides,
    ) -> Result<Self, ConfigError> {
        let explicit = path.or_else(|| env.get("MOCKPILOT_CONFIG").map(Path::new));
        let selected = explicit.unwrap_or_else(|| Path::new("mockpilot.toml"));
        let contents = match std::fs::read_to_string(selected) {
            Ok(contents) => Some(contents),
            Err(error) if explicit.is_none() && error.kind() == std::io::ErrorKind::NotFound => {
                None
            }
            Err(error) => {
                return Err(ConfigError(format!(
                    "Cannot read configuration file {}: {}",
                    selected.display(),
                    error.kind()
                )))
            }
        };
        Self::from_sources(contents.as_deref(), env, overrides)
    }

    /// Pure configuration resolution for callers and tests without global env mutation.
    pub fn from_sources(
        toml: Option<&str>,
        env: &HashMap<String, String>,
        overrides: ConfigOverrides,
    ) -> Result<Self, ConfigError> {
        let mut config: Self = match toml {
            Some(contents) => toml::from_str(contents).map_err(|_| {
                ConfigError("Invalid TOML configuration: check field names and value types".into())
            })?,
            None => Self::default(),
        };
        macro_rules! parsed {
            ($name:literal, $field:expr) => {
                if let Some(value) = env.get($name) {
                    $field = value
                        .parse()
                        .map_err(|_| ConfigError(concat!("Invalid ", $name).into()))?;
                }
            };
        }
        macro_rules! text {
            ($name:literal, $field:expr) => {
                if let Some(value) = env.get($name) {
                    $field = value.clone();
                }
            };
        }
        parsed!("MOCKPILOT_PORT", config.server.port);
        parsed!("MOCKPILOT_ADMIN_PORT", config.server.admin_port);
        text!("MOCKPILOT_BIND", config.server.bind);
        text!("MOCKPILOT_ADMIN_BIND", config.server.admin_bind);
        if let Some(value) = env.get("MOCKPILOT_ADMIN_API_KEY") {
            config.server.admin_api_key = Some(value.clone());
        }
        if let Some(value) = env.get("MOCKPILOT_ADMIN_ALLOWED_ORIGINS") {
            config.server.admin_allowed_origins = value
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .collect();
        }
        parsed!("MOCKPILOT_STORAGE_BACKEND", config.storage.backend);
        text!("MOCKPILOT_STORAGE_PATH", config.storage.path);
        if let Some(value) = env.get("MOCKPILOT_POSTGRES_URL") {
            config.storage.postgres_url = Some(value.clone());
        }
        parsed!("MOCKPILOT_JOURNAL_MAX_ENTRIES", config.journal.max_entries);
        parsed!("MOCKPILOT_JOURNAL_ENABLED", config.journal.enabled);
        parsed!("MOCKPILOT_TLS_ENABLED", config.tls.enabled);
        parsed!("MOCKPILOT_UI_ENABLED", config.ui.enabled);
        parsed!(
            "MOCKPILOT_PROXY_CONNECT_TIMEOUT_SECS",
            config.recording.proxy_connect_timeout_secs
        );
        parsed!(
            "MOCKPILOT_PROXY_TIMEOUT_SECS",
            config.recording.proxy_timeout_secs
        );
        macro_rules! override_value {
            ($field:expr, $value:expr) => {
                if let Some(value) = $value {
                    $field = value;
                }
            };
        }
        override_value!(config.server.port, overrides.port);
        override_value!(config.server.admin_port, overrides.admin_port);
        override_value!(config.server.bind, overrides.bind);
        override_value!(config.server.admin_bind, overrides.admin_bind);
        if overrides.admin_api_key.is_some() {
            config.server.admin_api_key = overrides.admin_api_key;
        }
        override_value!(
            config.server.admin_allowed_origins,
            overrides.admin_allowed_origins
        );
        override_value!(config.storage.backend, overrides.storage_backend);
        override_value!(config.storage.path, overrides.storage_path);
        if overrides.postgres_url.is_some() {
            config.storage.postgres_url = overrides.postgres_url;
        }
        override_value!(config.journal.max_entries, overrides.journal_max_entries);
        config.validate()?;
        Ok(config)
    }

    /// Reject options which the runtime cannot honor instead of silently accepting them.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let invalid = |message: &str| Err(ConfigError(message.to_string()));
        if self.tls.enabled {
            return invalid(
                "tls.enabled=true is not supported; terminate TLS at a trusted reverse proxy",
            );
        }
        if !self.journal.enabled {
            return invalid("journal.enabled=false is not supported");
        }
        if !self.ui.enabled {
            return invalid("ui.enabled=false is not supported");
        }
        if self.server.bind.trim().is_empty() || self.server.admin_bind.trim().is_empty() {
            return invalid("server bind addresses must not be empty");
        }
        if self.server.admin_api_key.as_ref().is_some_and(|key| {
            key.is_empty() || !key.bytes().all(|byte| (33..=126).contains(&byte))
        }) {
            return invalid(
                "admin API key must contain nonempty printable ASCII without whitespace",
            );
        }
        for origin in &self.server.admin_allowed_origins {
            let Ok(url) = url::Url::parse(origin) else {
                return invalid("Invalid admin CORS origin");
            };
            if !matches!(url.scheme(), "http" | "https")
                || url.host_str().is_none()
                || url.path() != "/"
                || url.query().is_some()
                || url.fragment().is_some()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.origin().ascii_serialization() != *origin
            {
                return invalid(
                    "Admin CORS origins must be exact HTTP(S) origins without paths or credentials",
                );
            }
        }
        if self.storage.backend == StorageBackend::Sqlite && self.storage.path.trim().is_empty() {
            return invalid("SQLite storage path must not be empty");
        }
        if self.storage.backend == StorageBackend::Postgres {
            let Some(value) = &self.storage.postgres_url else {
                return invalid(
                    "PostgreSQL storage requires postgres_url or MOCKPILOT_POSTGRES_URL",
                );
            };
            let Ok(url) = url::Url::parse(value) else {
                return invalid("Invalid PostgreSQL URL");
            };
            if !matches!(url.scheme(), "postgres" | "postgresql") || url.host_str().is_none() {
                return invalid("Invalid PostgreSQL URL");
            }
        }
        if self.journal.max_entries == 0 {
            return invalid("journal.max_entries must be greater than zero");
        }
        if self.recording.proxy_timeout_secs == 0 || self.recording.proxy_connect_timeout_secs == 0
        {
            return invalid("Recording proxy timeouts must be greater than zero");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(entries: &[(&str, &str)]) -> HashMap<String, String> {
        entries
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn precedence_and_unset_fields() {
        let config = MockPilotConfig::from_sources(
            Some(
                r#"
[server]
port = 9000
admin_port = 9001
admin_api_key = "file-key"
[storage]
backend = "memory"
path = "file.db"
[journal]
max_entries = 40
"#,
            ),
            &env(&[
                ("MOCKPILOT_PORT", "9100"),
                ("MOCKPILOT_STORAGE_PATH", "env.db"),
                ("MOCKPILOT_ADMIN_API_KEY", "env-key"),
                ("MOCKPILOT_JOURNAL_MAX_ENTRIES", "50"),
            ]),
            ConfigOverrides {
                port: Some(9200),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(config.server.port, 9200);
        assert_eq!(config.server.admin_port, 9001);
        assert_eq!(config.server.admin_api_key.as_deref(), Some("env-key"));
        assert_eq!(config.server.bind, "0.0.0.0");
        assert_eq!(config.storage.backend, StorageBackend::Memory);
        assert_eq!(config.storage.path, "env.db");
        assert_eq!(config.journal.max_entries, 50);
    }

    #[test]
    fn invalid_sources_fail_without_echoing_secrets() {
        for text in [
            "[storage]\nbackend='bad-secret'",
            "[server]\nport='bad-secret'",
            "[server]\nadmin_apikey='bad-secret'",
        ] {
            let error =
                MockPilotConfig::from_sources(Some(text), &HashMap::new(), Default::default())
                    .unwrap_err();
            assert!(!error.to_string().contains("bad-secret"));
        }
        let error = MockPilotConfig::from_sources(
            None,
            &env(&[("MOCKPILOT_PORT", "bad-secret")]),
            Default::default(),
        )
        .unwrap_err();
        assert_eq!(error.to_string(), "Invalid MOCKPILOT_PORT");
    }

    #[test]
    fn unsupported_and_invalid_settings_fail() {
        for text in [
            "[tls]\nenabled=true",
            "[journal]\nenabled=false",
            "[ui]\nenabled=false",
            "[journal]\nmax_entries=0",
            "[storage]\nbackend='postgres'",
            "[server]\nadmin_api_key=''",
            "[server]\nadmin_allowed_origins=['https://example.com/path']",
        ] {
            assert!(
                MockPilotConfig::from_sources(Some(text), &HashMap::new(), Default::default())
                    .is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn storage_and_cors_env_are_honored() {
        let config = MockPilotConfig::from_sources(
            None,
            &env(&[
                ("MOCKPILOT_STORAGE_BACKEND", "postgres"),
                ("MOCKPILOT_POSTGRES_URL", "postgresql://u:p@localhost/db"),
                (
                    "MOCKPILOT_ADMIN_ALLOWED_ORIGINS",
                    "http://localhost:5173, https://example.com",
                ),
                ("MOCKPILOT_ADMIN_BIND", "0.0.0.0"),
            ]),
            Default::default(),
        )
        .unwrap();
        assert_eq!(config.storage.backend, StorageBackend::Postgres);
        assert_eq!(config.server.admin_allowed_origins.len(), 2);
        assert_eq!(config.server.admin_bind, "0.0.0.0");
    }

    #[test]
    fn explicit_file_is_required_and_loaded() {
        let path =
            std::env::temp_dir().join(format!("mockpilot-config-{}.toml", uuid::Uuid::new_v4()));
        assert!(
            MockPilotConfig::load_with_env(Some(&path), &HashMap::new(), Default::default())
                .is_err()
        );
        std::fs::write(&path, "[storage]\nbackend='memory'").unwrap();
        let config =
            MockPilotConfig::load_with_env(Some(&path), &HashMap::new(), Default::default())
                .unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(config.storage.backend, StorageBackend::Memory);
    }

    #[test]
    fn explicit_config_path_overrides_environment_path() {
        let path =
            std::env::temp_dir().join(format!("mockpilot-config-{}.toml", uuid::Uuid::new_v4()));
        std::fs::write(&path, "[storage]\nbackend='memory'").unwrap();
        let file_env = env(&[("MOCKPILOT_CONFIG", path.to_str().unwrap())]);
        let selected = MockPilotConfig::load_with_env(None, &file_env, Default::default()).unwrap();
        assert_eq!(selected.storage.backend, StorageBackend::Memory);
        let missing_path = path.with_extension("missing");
        assert!(
            MockPilotConfig::load_with_env(Some(&missing_path), &file_env, Default::default())
                .is_err()
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn explicit_overrides_apply_to_storage_auth_cors_and_journal() {
        let config = MockPilotConfig::from_sources(
            None,
            &env(&[
                ("MOCKPILOT_STORAGE_BACKEND", "postgres"),
                (
                    "MOCKPILOT_POSTGRES_URL",
                    "postgresql://user:secret@localhost/db",
                ),
                ("MOCKPILOT_ADMIN_API_KEY", "env-key"),
                ("MOCKPILOT_ADMIN_ALLOWED_ORIGINS", "https://example.com"),
                ("MOCKPILOT_JOURNAL_MAX_ENTRIES", "40"),
            ]),
            ConfigOverrides {
                storage_backend: Some(StorageBackend::Sqlite),
                storage_path: Some("chosen.db".into()),
                admin_api_key: Some("cli-key".into()),
                admin_allowed_origins: Some(Vec::new()),
                journal_max_entries: Some(7),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(config.storage.backend, StorageBackend::Sqlite);
        assert_eq!(config.storage.path, "chosen.db");
        assert_eq!(config.server.admin_api_key.as_deref(), Some("cli-key"));
        assert!(config.server.admin_allowed_origins.is_empty());
        assert_eq!(config.journal.max_entries, 7);
    }
}
