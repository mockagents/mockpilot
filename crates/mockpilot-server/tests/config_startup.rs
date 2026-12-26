//! Configuration failures must resolve before storage initialization or listeners.
//! These tests deliberately poll without a Tokio runtime or external services.

use mockpilot_core::config::{MockPilotConfig, StorageBackend};
use mockpilot_server::start_server_with_config;
use std::future::Future;
use std::task::{Context, Poll, Waker};

fn immediate_startup_error(config: MockPilotConfig) -> String {
    let mut startup = Box::pin(start_server_with_config(0, 0, config));
    let mut context = Context::from_waker(Waker::noop());
    match startup.as_mut().poll(&mut context) {
        Poll::Ready(Err(error)) => error.to_string(),
        Poll::Ready(Ok(())) => panic!("invalid configuration unexpectedly started successfully"),
        Poll::Pending => panic!("invalid configuration reached asynchronous startup"),
    }
}

fn memory_config() -> MockPilotConfig {
    let mut config = MockPilotConfig::default();
    // Avoid filesystem storage even if validation ordering regresses.
    config.storage.backend = StorageBackend::Memory;
    config
}

#[test]
fn unsupported_tls_is_rejected_before_startup() {
    let mut config = memory_config();
    config.tls.enabled = true;
    let error = immediate_startup_error(config);
    assert!(
        error.contains("tls.enabled=true is not supported"),
        "{error}"
    );
}

#[test]
fn disabled_journal_and_ui_are_not_silently_ignored() {
    let mut config = memory_config();
    config.journal.enabled = false;
    assert!(immediate_startup_error(config).contains("journal.enabled=false is not supported"));

    let mut config = memory_config();
    config.ui.enabled = false;
    assert!(immediate_startup_error(config).contains("ui.enabled=false is not supported"));
}

#[test]
fn invalid_journal_limit_is_rejected_before_startup() {
    let mut config = memory_config();
    config.journal.max_entries = 0;
    assert!(
        immediate_startup_error(config).contains("journal.max_entries must be greater than zero")
    );
}

#[test]
fn missing_postgres_url_is_rejected_without_connecting() {
    let mut config = memory_config();
    config.storage.backend = StorageBackend::Postgres;
    config.storage.postgres_url = None;
    assert!(immediate_startup_error(config).contains("PostgreSQL storage requires postgres_url"));
}

#[cfg(not(feature = "postgres"))]
#[test]
fn unavailable_postgres_backend_fails_instead_of_using_memory() {
    let mut config = memory_config();
    config.storage.backend = StorageBackend::Postgres;
    config.storage.postgres_url =
        Some("postgresql://test:sentinel-secret@127.0.0.1:1/unused".into());
    let error = immediate_startup_error(config);
    assert!(
        error.contains("PostgreSQL support is not compiled in"),
        "{error}"
    );
    assert!(error.contains("--features postgres"), "{error}");
    assert!(!error.contains("sentinel-secret"));
    assert!(!error.contains("postgresql://"));
}
