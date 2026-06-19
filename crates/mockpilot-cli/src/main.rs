use anyhow::Result;
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

mod commands;

#[derive(Parser)]
#[command(
    name = "mockpilot",
    version,
    about = "MockPilot - Fast, feature-rich API mock server",
    long_about = "MockPilot is a next-generation API mock server with a rich web UI,\nmulti-protocol support, and contract testing built-in."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the mock server
    Start {
        /// Port for the mock server
        #[arg(short, long, default_value = "8080", env = "MOCKPILOT_PORT")]
        port: u16,

        /// Port for the admin API
        #[arg(short, long, default_value = "8081", env = "MOCKPILOT_ADMIN_PORT")]
        admin_port: u16,

        /// Bind address for the mock server
        #[arg(short, long, default_value = "0.0.0.0", env = "MOCKPILOT_BIND")]
        bind: String,

        /// Bind address for the admin API (defaults to localhost-only; expose
        /// beyond 127.0.0.1 only when network-isolated, behind an
        /// authenticating proxy, or with --admin-api-key set)
        #[arg(long, default_value = "127.0.0.1", env = "MOCKPILOT_ADMIN_BIND")]
        admin_bind: String,

        /// Optional admin API key. When set, admin requests must send it via
        /// `X-API-Key` or `Authorization: Bearer <key>` (health/version exempt).
        #[arg(long, env = "MOCKPILOT_ADMIN_API_KEY")]
        admin_api_key: Option<String>,

        /// Comma-separated allowed CORS origins for the admin API. Empty =
        /// permissive (any origin).
        #[arg(long, value_delimiter = ',', env = "MOCKPILOT_ADMIN_ALLOWED_ORIGINS")]
        admin_allowed_origins: Vec<String>,
    },

    /// Import stubs from a file or directory
    Import {
        /// Path to stub file(s) — JSON or YAML
        path: String,
    },

    /// Export all stubs to a file
    Export {
        /// Output file path
        #[arg(short, long, default_value = "stubs.json")]
        output: String,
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
            port,
            admin_port,
            bind,
            admin_bind,
            admin_api_key,
            admin_allowed_origins,
        } => {
            commands::start::run(
                port,
                admin_port,
                bind,
                admin_bind,
                admin_api_key,
                admin_allowed_origins,
            )
            .await?;
        }
        Commands::Import { path } => {
            commands::import::run(&path).await?;
        }
        Commands::Export { output } => {
            commands::export::run(&output).await?;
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
            } => {
                assert_eq!(port, 8080);
                assert_eq!(admin_port, 8081);
                assert_eq!(bind, "0.0.0.0");
                assert_eq!(admin_bind, "127.0.0.1");
                assert!(admin_api_key.is_none());
                assert!(admin_allowed_origins.is_empty());
            }
            _ => panic!("Expected Start command"),
        }
    }

    #[test]
    fn test_parse_start_custom_ports() {
        let cli =
            Cli::try_parse_from(["mockpilot", "start", "--port", "9090", "--admin-port", "9091"])
                .unwrap();
        match cli.command {
            Commands::Start {
                port, admin_port, ..
            } => {
                assert_eq!(port, 9090);
                assert_eq!(admin_port, 9091);
            }
            _ => panic!("Expected Start command"),
        }
    }

    #[test]
    fn test_parse_start_short_flags() {
        let cli = Cli::try_parse_from(["mockpilot", "start", "-p", "3000", "-a", "3001", "-b", "127.0.0.1"])
            .unwrap();
        match cli.command {
            Commands::Start {
                port,
                admin_port,
                bind,
                ..
            } => {
                assert_eq!(port, 3000);
                assert_eq!(admin_port, 3001);
                assert_eq!(bind, "127.0.0.1");
            }
            _ => panic!("Expected Start command"),
        }
    }

    #[test]
    fn test_parse_import() {
        let cli = Cli::try_parse_from(["mockpilot", "import", "/tmp/stubs"]).unwrap();
        match cli.command {
            Commands::Import { path } => {
                assert_eq!(path, "/tmp/stubs");
            }
            _ => panic!("Expected Import command"),
        }
    }

    #[test]
    fn test_parse_export_default() {
        let cli = Cli::try_parse_from(["mockpilot", "export"]).unwrap();
        match cli.command {
            Commands::Export { output } => {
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
            Commands::Export { output } => {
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
