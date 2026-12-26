use anyhow::Result;
use clap::{Parser, Subcommand};
use mockpilot_core::config::{ConfigOverrides, StorageBackend};
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

mod commands;

#[derive(Parser)]
#[command(
    name = "mockpilot",
    version,
    about = "MockPilot - Fast, feature-rich API mock server",
    long_about = "MockPilot serves configurable API mocks with an admin API and web UI."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the mock server
    Start {
        /// Explicit TOML configuration file (otherwise MOCKPILOT_CONFIG or mockpilot.toml)
        #[arg(long)]
        config: Option<PathBuf>,
        /// Port for the mock server
        #[arg(short, long)]
        port: Option<u16>,

        /// Port for the admin API
        #[arg(short, long)]
        admin_port: Option<u16>,

        /// Bind address for the mock server
        #[arg(short, long)]
        bind: Option<String>,

        /// Bind address for the admin API (defaults to localhost-only; expose
        /// beyond 127.0.0.1 only when network-isolated, behind an
        /// authenticating proxy, or with --admin-api-key set)
        #[arg(long)]
        admin_bind: Option<String>,

        /// Optional admin API key. When set, admin requests must send it via
        /// `X-API-Key` or `Authorization: Bearer <key>` (health/version exempt).
        #[arg(long)]
        admin_api_key: Option<String>,

        /// Comma-separated allowed CORS origins for the admin API. Empty =
        /// permissive (any origin).
        #[arg(long, value_delimiter = ',')]
        admin_allowed_origins: Option<Vec<String>>,

        #[arg(long)]
        storage_backend: Option<StorageBackend>,
        #[arg(long)]
        storage_path: Option<String>,
        #[arg(long)]
        postgres_url: Option<String>,
        #[arg(long)]
        journal_max_entries: Option<u64>,
    },

    /// Import stubs from a file or directory
    Import {
        /// Path to stub file(s) — JSON or YAML
        path: String,
        #[command(flatten)]
        connection: commands::connection::AdminConnection,
    },

    /// Export all stubs to a file
    Export {
        /// Output file path
        #[arg(short, long, default_value = "stubs.json")]
        output: String,
        #[command(flatten)]
        connection: commands::connection::AdminConnection,
    },

    /// Show server version
    Version,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("mockpilot=info".parse()?))
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Start {
            config,
            port,
            admin_port,
            bind,
            admin_bind,
            admin_api_key,
            admin_allowed_origins,
            storage_backend,
            storage_path,
            postgres_url,
            journal_max_entries,
        } => {
            commands::start::run(
                config.as_deref(),
                ConfigOverrides {
                    port,
                    admin_port,
                    bind,
                    admin_bind,
                    admin_api_key,
                    admin_allowed_origins,
                    storage_backend,
                    storage_path,
                    postgres_url,
                    journal_max_entries,
                },
            )
            .await?;
        }
        Commands::Import { path, connection } => {
            commands::import::run(&path, &connection).await?;
        }
        Commands::Export { output, connection } => {
            commands::export::run(&output, &connection).await?;
        }
        Commands::Version => {
            println!("MockPilot v{}", env!("CARGO_PKG_VERSION"));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_start_defaults() {
        let cli = Cli::try_parse_from(["mockpilot", "start"]).unwrap();
        match cli.command {
            Commands::Start {
                port,
                admin_port,
                bind,
                admin_bind,
                admin_api_key,
                admin_allowed_origins,
                ..
            } => {
                assert_eq!(port, None);
                assert_eq!(admin_port, None);
                assert_eq!(bind, None);
                assert_eq!(admin_bind, None);
                assert!(admin_api_key.is_none());
                assert!(admin_allowed_origins.is_none());
            }
            _ => panic!("Expected Start command"),
        }
    }

    #[test]
    fn test_parse_start_custom_ports() {
        let cli = Cli::try_parse_from([
            "mockpilot",
            "start",
            "--port",
            "9090",
            "--admin-port",
            "9091",
        ])
        .unwrap();
        match cli.command {
            Commands::Start {
                port, admin_port, ..
            } => {
                assert_eq!(port, Some(9090));
                assert_eq!(admin_port, Some(9091));
            }
            _ => panic!("Expected Start command"),
        }
    }

    #[test]
    fn test_parse_start_short_flags() {
        let cli = Cli::try_parse_from([
            "mockpilot",
            "start",
            "-p",
            "3000",
            "-a",
            "3001",
            "-b",
            "127.0.0.1",
        ])
        .unwrap();
        match cli.command {
            Commands::Start {
                port,
                admin_port,
                bind,
                ..
            } => {
                assert_eq!(port, Some(3000));
                assert_eq!(admin_port, Some(3001));
                assert_eq!(bind.as_deref(), Some("127.0.0.1"));
            }
            _ => panic!("Expected Start command"),
        }
    }

    #[test]
    fn test_parse_import() {
        let cli = Cli::try_parse_from(["mockpilot", "import", "/tmp/stubs"]).unwrap();
        match cli.command {
            Commands::Import { path, .. } => {
                assert_eq!(path, "/tmp/stubs");
            }
            _ => panic!("Expected Import command"),
        }
    }

    #[test]
    fn test_parse_export_default() {
        let cli = Cli::try_parse_from(["mockpilot", "export"]).unwrap();
        match cli.command {
            Commands::Export { output, .. } => {
                assert_eq!(output, "stubs.json");
            }
            _ => panic!("Expected Export command"),
        }
    }

    #[test]
    fn test_parse_export_custom_output() {
        let cli =
            Cli::try_parse_from(["mockpilot", "export", "--output", "my_stubs.json"]).unwrap();
        match cli.command {
            Commands::Export { output, .. } => {
                assert_eq!(output, "my_stubs.json");
            }
            _ => panic!("Expected Export command"),
        }
    }

    #[test]
    fn test_parse_version() {
        let cli = Cli::try_parse_from(["mockpilot", "version"]).unwrap();
        assert!(matches!(cli.command, Commands::Version));
    }

    #[test]
    fn test_parse_no_subcommand_fails() {
        let result = Cli::try_parse_from(["mockpilot"]);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_unknown_subcommand_fails() {
        let result = Cli::try_parse_from(["mockpilot", "unknown"]);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_import_missing_path_fails() {
        let result = Cli::try_parse_from(["mockpilot", "import"]);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_start_invalid_port_fails() {
        let result = Cli::try_parse_from(["mockpilot", "start", "--port", "not_a_number"]);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_start_port_overflow_fails() {
        let result = Cli::try_parse_from(["mockpilot", "start", "--port", "99999"]);
        assert!(result.is_err());
    }
}
