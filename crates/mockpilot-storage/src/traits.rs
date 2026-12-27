use async_trait::async_trait;
use chrono::{DateTime, Utc};
use mockpilot_core::contract::Contract;
use mockpilot_core::journal::ServeEvent;
use mockpilot_core::scenario::Scenario;
use mockpilot_core::stub::graphql::GraphqlStub;
use mockpilot_core::stub::grpc::GrpcStub;
use mockpilot_core::stub::sse::SseStub;
use mockpilot_core::stub::websocket::WebSocketStub;
use mockpilot_core::stub::StubMapping;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Database error: {0}")]
    Database(String),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

pub type StorageResult<T> = Result<T, StorageError>;

#[async_trait]
pub trait StubStore: Send + Sync + 'static {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<StubMapping>>;
    async fn get_all(&self) -> StorageResult<Vec<StubMapping>>;
    /// Fetch multiple stubs by id in a single operation. Used by the hot match
    /// path to avoid an N+1 lookup over candidate stubs. Order is unspecified;
    /// missing ids are omitted.
    async fn get_by_ids(&self, ids: &[Uuid]) -> StorageResult<Vec<StubMapping>>;
    async fn insert(&self, stub: &StubMapping) -> StorageResult<()>;
    async fn update(&self, stub: &StubMapping) -> StorageResult<()>;
    async fn delete(&self, id: &Uuid) -> StorageResult<bool>;
    async fn clear(&self) -> StorageResult<()>;
    async fn count(&self) -> StorageResult<u64>;

    // Batch operations — a key improvement over WireMock
    async fn insert_batch(&self, stubs: &[StubMapping]) -> StorageResult<()>;
    async fn delete_batch(&self, ids: &[Uuid]) -> StorageResult<u64>;
}

#[async_trait]
pub trait JournalStore: Send + Sync + 'static {
    async fn add(&self, event: &ServeEvent) -> StorageResult<()>;
    async fn get(&self, id: &Uuid) -> StorageResult<Option<ServeEvent>>;
    async fn get_recent(&self, limit: u64, offset: u64) -> StorageResult<Vec<ServeEvent>>;
    async fn count(&self) -> StorageResult<u64>;
    async fn clear(&self) -> StorageResult<()>;

    // Indexed queries — fixes WireMock's O(n) journal scanning
    async fn find_by_url(&self, url_pattern: &str) -> StorageResult<Vec<ServeEvent>>;
    async fn find_by_stub_id(&self, stub_id: &Uuid) -> StorageResult<Vec<ServeEvent>>;
    async fn find_by_time_range(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> StorageResult<Vec<ServeEvent>>;

    // Efficient eviction — single SQL DELETE instead of WireMock's while loop
    async fn evict_oldest(&self, max_entries: u64) -> StorageResult<u64>;
}

#[async_trait]
pub trait ScenarioStore: Send + Sync + 'static {
    async fn get(&self, name: &str) -> StorageResult<Option<Scenario>>;
    async fn get_all(&self) -> StorageResult<Vec<Scenario>>;
    async fn set_state(&self, name: &str, state: &str) -> StorageResult<()>;
    async fn reset(&self, name: &str) -> StorageResult<()>;
    async fn reset_all(&self) -> StorageResult<()>;
    async fn create_or_update(&self, scenario: &Scenario) -> StorageResult<()>;
}

#[async_trait]
pub trait ContractStore: Send + Sync + 'static {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<Contract>>;
    async fn get_all(&self) -> StorageResult<Vec<Contract>>;
    async fn insert(&self, contract: &Contract) -> StorageResult<()>;
    async fn delete(&self, id: &Uuid) -> StorageResult<bool>;
}

#[async_trait]
pub trait SseStubStore: Send + Sync + 'static {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<SseStub>>;
    async fn get_all(&self) -> StorageResult<Vec<SseStub>>;
    async fn insert(&self, stub: &SseStub) -> StorageResult<()>;
    async fn delete(&self, id: &Uuid) -> StorageResult<bool>;
    async fn find_by_url(&self, url: &str) -> StorageResult<Vec<SseStub>>;
    async fn clear(&self) -> StorageResult<()>;
}

#[async_trait]
pub trait WebSocketStubStore: Send + Sync + 'static {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<WebSocketStub>>;
    async fn get_all(&self) -> StorageResult<Vec<WebSocketStub>>;
    async fn insert(&self, stub: &WebSocketStub) -> StorageResult<()>;
    async fn delete(&self, id: &Uuid) -> StorageResult<bool>;
    async fn find_by_url(&self, url: &str) -> StorageResult<Vec<WebSocketStub>>;
    async fn clear(&self) -> StorageResult<()>;
}

#[async_trait]
pub trait GraphqlStubStore: Send + Sync + 'static {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<GraphqlStub>>;
    async fn get_all(&self) -> StorageResult<Vec<GraphqlStub>>;
    async fn insert(&self, stub: &GraphqlStub) -> StorageResult<()>;
    async fn delete(&self, id: &Uuid) -> StorageResult<bool>;
    async fn clear(&self) -> StorageResult<()>;
}

#[async_trait]
pub trait GrpcStubStore: Send + Sync + 'static {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<GrpcStub>>;
    async fn get_all(&self) -> StorageResult<Vec<GrpcStub>>;
    async fn insert(&self, stub: &GrpcStub) -> StorageResult<()>;
    async fn delete(&self, id: &Uuid) -> StorageResult<bool>;
    async fn find_by_service_method(
        &self,
        service: &str,
        method: &str,
    ) -> StorageResult<Vec<GrpcStub>>;
    async fn clear(&self) -> StorageResult<()>;
}

/// Backend-specific reset implementation; SQL backends must use one transaction
/// across all tables, not independent store operations.
pub(crate) enum ResetBackend {
    Memory,
    Sqlite(crate::sqlite::SqlitePool),
    #[cfg(feature = "postgres")]
    Postgres(crate::postgres::PostgresPool),
}

/// Shared request admission and session invalidation for a single server.
/// Mock requests hold a read guard until all their writes complete; admin
/// mutations hold a write guard. Both listeners share the same Storage.
pub struct ResetIsolation {
    pub gate: std::sync::Arc<tokio::sync::RwLock<()>>,
    sessions: tokio::sync::watch::Sender<u64>,
}

impl Default for ResetIsolation {
    fn default() -> Self {
        Self {
            gate: Default::default(),
            sessions: tokio::sync::watch::channel(0).0,
        }
    }
}

impl ResetIsolation {
    /// Subscribe while holding the gate, so lookup and subscription belong to
    /// the same generation. Successful reset invalidates long-lived streams.
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<u64> {
        self.sessions.subscribe()
    }

    /// Call only under the exclusive gate, after durable reset has succeeded.
    pub fn invalidate_sessions(&self) {
        self.sessions
            .send_modify(|generation| *generation = generation.wrapping_add(1));
    }
}

/// Unified storage facade that holds all store implementations.
pub struct Storage {
    pub isolation: ResetIsolation,
    pub(crate) reset_backend: ResetBackend,
    pub stubs: Box<dyn StubStore>,
    pub journal: Box<dyn JournalStore>,
    pub scenarios: Box<dyn ScenarioStore>,
    pub contracts: Box<dyn ContractStore>,
    pub sse_stubs: Box<dyn SseStubStore>,
    pub websocket_stubs: Box<dyn WebSocketStubStore>,
    pub graphql_stubs: Box<dyn GraphqlStubStore>,
    pub grpc_stubs: Box<dyn GrpcStubStore>,
}

impl Storage {
    /// Reset all persisted state while retaining scenario definitions.
    /// The caller must hold the exclusive isolation gate through publication
    /// of the new router/session state. Direct store access is not gated.
    pub async fn reset_stores(&self) -> StorageResult<()> {
        match &self.reset_backend {
            ResetBackend::Memory => {
                // Built-in memory stores are infallible and do not suspend.
                // Keep contract errors ahead of the other stores (including
                // the injectable contract-store adapter used by route tests).
                for contract in self.contracts.get_all().await? {
                    self.contracts.delete(&contract.id).await?;
                }
                self.stubs.clear().await?;
                self.journal.clear().await?;
                self.scenarios.reset_all().await?;
                self.sse_stubs.clear().await?;
                self.websocket_stubs.clear().await?;
                self.graphql_stubs.clear().await?;
                self.grpc_stubs.clear().await?;
                Ok(())
            }
            ResetBackend::Sqlite(pool) => crate::sqlite::reset_stores(pool.clone()).await,
            #[cfg(feature = "postgres")]
            ResetBackend::Postgres(pool) => crate::postgres::reset_stores(pool).await,
        }
    }
}
