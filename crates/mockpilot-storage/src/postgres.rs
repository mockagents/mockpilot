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
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use uuid::Uuid;

use crate::traits::*;

pub type PostgresPool = PgPool;

/// Create PostgreSQL storage with connection pool and run migrations.
pub async fn create_postgres_storage(database_url: &str) -> Result<crate::Storage, StorageError> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(database_url)
        .await
        .map_err(|e| StorageError::Database(format!("Failed to connect to PostgreSQL: {}", e)))?;

    run_migrations(&pool).await?;

    Ok(crate::Storage {
        isolation: ResetIsolation::default(),
        reset_backend: ResetBackend::Postgres(pool.clone()),
        stubs: Box::new(PostgresStubStore::new(pool.clone())),
        journal: Box::new(PostgresJournalStore::new(pool.clone())),
        scenarios: Box::new(PostgresScenarioStore::new(pool.clone())),
        contracts: Box::new(PostgresContractStore::new(pool.clone())),
        sse_stubs: Box::new(PostgresSseStubStore::new(pool.clone())),
        websocket_stubs: Box::new(PostgresWebSocketStubStore::new(pool.clone())),
        graphql_stubs: Box::new(PostgresGraphqlStubStore::new(pool.clone())),
        grpc_stubs: Box::new(PostgresGrpcStubStore::new(pool)),
    })
}

/// Reset every adapter in a single transaction. Lock tables against other
/// writers for the transaction; multi-instance router/session coordination is
/// outside the single-server isolation contract.
pub(crate) async fn reset_stores(pool: &PgPool) -> StorageResult<()> {
    let db_error = |e: sqlx::Error| StorageError::Database(e.to_string());
    let mut tx = pool.begin().await.map_err(db_error)?;
    sqlx::query(
        "LOCK TABLE contracts, stubs, journal, sse_stubs, websocket_stubs,
         graphql_stubs, grpc_stubs, scenarios IN SHARE ROW EXCLUSIVE MODE",
    )
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    for statement in [
        "DELETE FROM contracts",
        "DELETE FROM stubs",
        "DELETE FROM journal",
        "DELETE FROM sse_stubs",
        "DELETE FROM websocket_stubs",
        "DELETE FROM graphql_stubs",
        "DELETE FROM grpc_stubs",
    ] {
        sqlx::query(statement)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
    }
    let rows: Vec<(String, serde_json::Value)> = sqlx::query_as("SELECT name, data FROM scenarios")
        .fetch_all(&mut *tx)
        .await
        .map_err(db_error)?;
    for (name, data) in rows {
        let mut scenario: Scenario = serde_json::from_value(data)?;
        scenario.reset();
        sqlx::query("UPDATE scenarios SET data = $1, updated_at = NOW() WHERE name = $2")
            .bind(serde_json::to_value(&scenario)?)
            .bind(name)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
    }
    tx.commit().await.map_err(db_error)
}

async fn run_migrations(pool: &PgPool) -> Result<(), StorageError> {
    // Migration batches contain several DDL statements. PostgreSQL prepared
    // statements accept only one command; raw_sql uses the simple-query path.
    // These are static schema strings; request values still use bound queries.
    sqlx::raw_sql(
        "
        CREATE TABLE IF NOT EXISTS stubs (
            id UUID PRIMARY KEY,
            name TEXT,
            url_path TEXT,
            method TEXT,
            priority INTEGER NOT NULL DEFAULT 5,
            data JSONB NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        );
        CREATE INDEX IF NOT EXISTS idx_stubs_url_path ON stubs(url_path);
        CREATE INDEX IF NOT EXISTS idx_stubs_method ON stubs(method);
        CREATE INDEX IF NOT EXISTS idx_stubs_priority ON stubs(priority);
        ",
    )
    .execute(pool)
    .await
    .map_err(|e| StorageError::Database(format!("Stubs migration failed: {}", e)))?;

    sqlx::raw_sql(
        "
        CREATE TABLE IF NOT EXISTS journal (
            id UUID PRIMARY KEY,
            stub_id UUID,
            url TEXT NOT NULL,
            method TEXT NOT NULL,
            timestamp TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            duration_ms BIGINT NOT NULL DEFAULT 0,
            data JSONB NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_journal_timestamp ON journal(timestamp);
        CREATE INDEX IF NOT EXISTS idx_journal_stub_id ON journal(stub_id);
        CREATE INDEX IF NOT EXISTS idx_journal_url ON journal(url);
        ",
    )
    .execute(pool)
    .await
    .map_err(|e| StorageError::Database(format!("Journal migration failed: {}", e)))?;

    sqlx::raw_sql(
        "
        CREATE TABLE IF NOT EXISTS scenarios (
            name TEXT PRIMARY KEY,
            data JSONB NOT NULL,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        );
        ",
    )
    .execute(pool)
    .await
    .map_err(|e| StorageError::Database(format!("Scenarios migration failed: {}", e)))?;

    sqlx::raw_sql(
        "
        CREATE TABLE IF NOT EXISTS contracts (
            id UUID PRIMARY KEY,
            name TEXT NOT NULL,
            data JSONB NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        );
        CREATE INDEX IF NOT EXISTS idx_contracts_name ON contracts(name);
        ",
    )
    .execute(pool)
    .await
    .map_err(|e| StorageError::Database(format!("Contracts migration failed: {}", e)))?;

    sqlx::raw_sql(
        "
        CREATE TABLE IF NOT EXISTS sse_stubs (id UUID PRIMARY KEY, url_path TEXT, data JSONB NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT NOW());
        CREATE INDEX IF NOT EXISTS idx_sse_stubs_url ON sse_stubs(url_path);
        CREATE TABLE IF NOT EXISTS websocket_stubs (id UUID PRIMARY KEY, url_path TEXT, data JSONB NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT NOW());
        CREATE INDEX IF NOT EXISTS idx_websocket_stubs_url ON websocket_stubs(url_path);
        CREATE TABLE IF NOT EXISTS graphql_stubs (id UUID PRIMARY KEY, data JSONB NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT NOW());
        CREATE TABLE IF NOT EXISTS grpc_stubs (id UUID PRIMARY KEY, service TEXT, method TEXT, data JSONB NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT NOW());
        CREATE INDEX IF NOT EXISTS idx_grpc_stubs_svc_method ON grpc_stubs(service, method);
        ",
    )
    .execute(pool)
    .await
    .map_err(|e| StorageError::Database(format!("Protocol-stub migration failed: {}", e)))?;

    Ok(())
}

// === StubStore ===

pub struct PostgresStubStore {
    pool: PgPool,
}

impl PostgresStubStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl StubStore for PostgresStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<StubMapping>> {
        let row: Option<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM stubs WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;

        match row {
            Some((data,)) => {
                let stub: StubMapping = serde_json::from_value(data)?;
                Ok(Some(stub))
            }
            None => Ok(None),
        }
    }

    async fn get_all(&self) -> StorageResult<Vec<StubMapping>> {
        let rows: Vec<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM stubs ORDER BY priority, created_at")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;

        let mut stubs = Vec::with_capacity(rows.len());
        for (data,) in rows {
            match serde_json::from_value::<StubMapping>(data) {
                Ok(stub) => stubs.push(stub),
                Err(e) => tracing::warn!("Skipping unparseable stub row: {}", e),
            }
        }
        Ok(stubs)
    }

    async fn get_by_ids(&self, ids: &[Uuid]) -> StorageResult<Vec<StubMapping>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM stubs WHERE id = ANY($1)")
                .bind(ids)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;
        let mut stubs = Vec::with_capacity(rows.len());
        for (data,) in rows {
            match serde_json::from_value::<StubMapping>(data) {
                Ok(stub) => stubs.push(stub),
                Err(e) => tracing::warn!("Skipping unparseable stub row: {}", e),
            }
        }
        Ok(stubs)
    }

    async fn insert(&self, stub: &StubMapping) -> StorageResult<()> {
        let data = serde_json::to_value(stub)?;
        let url_path = stub.request.url.static_path().map(|s| s.to_string());
        let method = stub.request.method.map(|m| m.to_string());

        sqlx::query(
            "INSERT INTO stubs (id, name, url_path, method, priority, data, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (id) DO UPDATE SET
                name = EXCLUDED.name,
                url_path = EXCLUDED.url_path,
                method = EXCLUDED.method,
                priority = EXCLUDED.priority,
                data = EXCLUDED.data,
                updated_at = EXCLUDED.updated_at",
        )
        .bind(stub.id)
        .bind(&stub.name)
        .bind(&url_path)
        .bind(&method)
        .bind(stub.priority)
        .bind(&data)
        .bind(stub.created_at)
        .bind(stub.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;

        Ok(())
    }

    async fn update(&self, stub: &StubMapping) -> StorageResult<()> {
        self.insert(stub).await
    }

    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        let result = sqlx::query("DELETE FROM stubs WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }

    async fn clear(&self) -> StorageResult<()> {
        sqlx::query("DELETE FROM stubs")
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    }

    async fn count(&self) -> StorageResult<u64> {
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM stubs")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(count as u64)
    }

    async fn insert_batch(&self, stubs: &[StubMapping]) -> StorageResult<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;

        for stub in stubs {
            let data = serde_json::to_value(stub)?;
            let url_path = stub.request.url.static_path().map(|s| s.to_string());
            let method = stub.request.method.map(|m| m.to_string());

            sqlx::query(
                "INSERT INTO stubs (id, name, url_path, method, priority, data, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (id) DO UPDATE SET
                    name = EXCLUDED.name,
                    url_path = EXCLUDED.url_path,
                    method = EXCLUDED.method,
                    priority = EXCLUDED.priority,
                    data = EXCLUDED.data,
                    updated_at = EXCLUDED.updated_at",
            )
            .bind(stub.id)
            .bind(&stub.name)
            .bind(&url_path)
            .bind(&method)
            .bind(stub.priority)
            .bind(&data)
            .bind(stub.created_at)
            .bind(stub.updated_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;
        }

        tx.commit()
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    }

    async fn delete_batch(&self, ids: &[Uuid]) -> StorageResult<u64> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;

        let mut deleted = 0u64;
        for id in ids {
            let result = sqlx::query("DELETE FROM stubs WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;
            deleted += result.rows_affected();
        }

        tx.commit()
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(deleted)
    }
}

// === JournalStore ===

pub struct PostgresJournalStore {
    pool: PgPool,
}

impl PostgresJournalStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl JournalStore for PostgresJournalStore {
    async fn add(&self, event: &ServeEvent) -> StorageResult<()> {
        let data = serde_json::to_value(event)?;

        sqlx::query(
            "INSERT INTO journal (id, stub_id, url, method, timestamp, duration_ms, data)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(event.id)
        .bind(event.stub_id)
        .bind(&event.request.url)
        .bind(&event.request.method)
        .bind(event.timestamp)
        .bind(event.duration_ms.map(|d| d as i64).unwrap_or(0))
        .bind(&data)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;

        Ok(())
    }

    async fn get(&self, id: &Uuid) -> StorageResult<Option<ServeEvent>> {
        let row: Option<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM journal WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;

        match row {
            Some((data,)) => {
                let event: ServeEvent = serde_json::from_value(data)?;
                Ok(Some(event))
            }
            None => Ok(None),
        }
    }

    async fn get_recent(&self, limit: u64, offset: u64) -> StorageResult<Vec<ServeEvent>> {
        let rows: Vec<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM journal ORDER BY timestamp DESC LIMIT $1 OFFSET $2")
                .bind(limit as i64)
                .bind(offset as i64)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;

        let mut events = Vec::with_capacity(rows.len());
        for (data,) in rows {
            if let Ok(event) = serde_json::from_value::<ServeEvent>(data) {
                events.push(event);
            }
        }
        Ok(events)
    }

    async fn count(&self) -> StorageResult<u64> {
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM journal")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(count as u64)
    }

    async fn clear(&self) -> StorageResult<()> {
        sqlx::query("DELETE FROM journal")
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    }

    async fn find_by_url(&self, url_pattern: &str) -> StorageResult<Vec<ServeEvent>> {
        let pattern = format!("%{}%", url_pattern);
        let rows: Vec<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM journal WHERE url LIKE $1 ORDER BY timestamp DESC")
                .bind(&pattern)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;

        let mut events = Vec::with_capacity(rows.len());
        for (data,) in rows {
            if let Ok(event) = serde_json::from_value::<ServeEvent>(data) {
                events.push(event);
            }
        }
        Ok(events)
    }

    async fn find_by_stub_id(&self, stub_id: &Uuid) -> StorageResult<Vec<ServeEvent>> {
        let rows: Vec<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM journal WHERE stub_id = $1 ORDER BY timestamp DESC")
                .bind(stub_id)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;

        let mut events = Vec::with_capacity(rows.len());
        for (data,) in rows {
            if let Ok(event) = serde_json::from_value::<ServeEvent>(data) {
                events.push(event);
            }
        }
        Ok(events)
    }

    async fn find_by_time_range(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> StorageResult<Vec<ServeEvent>> {
        let rows: Vec<(serde_json::Value,)> = sqlx::query_as(
            "SELECT data FROM journal WHERE timestamp >= $1 AND timestamp <= $2 ORDER BY timestamp DESC",
        )
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;

        let mut events = Vec::with_capacity(rows.len());
        for (data,) in rows {
            if let Ok(event) = serde_json::from_value::<ServeEvent>(data) {
                events.push(event);
            }
        }
        Ok(events)
    }

    async fn evict_oldest(&self, max_entries: u64) -> StorageResult<u64> {
        let result = sqlx::query(
            "DELETE FROM journal WHERE id IN (
                SELECT id FROM journal ORDER BY timestamp ASC
                LIMIT GREATEST(0, (SELECT COUNT(*) FROM journal) - $1)
            )",
        )
        .bind(max_entries as i64)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;

        Ok(result.rows_affected())
    }
}

// === ScenarioStore ===

pub struct PostgresScenarioStore {
    pool: PgPool,
}

impl PostgresScenarioStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ScenarioStore for PostgresScenarioStore {
    async fn get(&self, name: &str) -> StorageResult<Option<Scenario>> {
        let row: Option<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM scenarios WHERE name = $1")
                .bind(name)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;

        match row {
            Some((data,)) => {
                let scenario: Scenario = serde_json::from_value(data)?;
                Ok(Some(scenario))
            }
            None => Ok(None),
        }
    }

    async fn get_all(&self) -> StorageResult<Vec<Scenario>> {
        let rows: Vec<(serde_json::Value,)> = sqlx::query_as("SELECT data FROM scenarios")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;

        let mut scenarios = Vec::with_capacity(rows.len());
        for (data,) in rows {
            if let Ok(scenario) = serde_json::from_value::<Scenario>(data) {
                scenarios.push(scenario);
            }
        }
        Ok(scenarios)
    }

    async fn set_state(&self, name: &str, state: &str) -> StorageResult<()> {
        // Atomic read-modify-write: lock the row with SELECT ... FOR UPDATE so
        // concurrent transitions serialize instead of clobbering each other
        // (MP-008 TOCTOU fix).
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;

        let row: Option<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM scenarios WHERE name = $1 FOR UPDATE")
                .bind(name)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;

        if let Some((data,)) = row {
            let mut scenario: Scenario = serde_json::from_value(data)?;
            scenario.transition_to(state);
            let data = serde_json::to_value(&scenario)?;
            sqlx::query("UPDATE scenarios SET data = $1, updated_at = NOW() WHERE name = $2")
                .bind(&data)
                .bind(name)
                .execute(&mut *tx)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;
        }

        tx.commit()
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    }

    async fn reset(&self, name: &str) -> StorageResult<()> {
        self.set_state(name, Scenario::STARTED).await
    }

    async fn reset_all(&self) -> StorageResult<()> {
        // Get all scenarios, reset each one
        let scenarios = self.get_all().await?;
        for mut scenario in scenarios {
            scenario.reset();
            let data = serde_json::to_value(&scenario)?;
            sqlx::query("UPDATE scenarios SET data = $1, updated_at = NOW() WHERE name = $2")
                .bind(&data)
                .bind(&scenario.name)
                .execute(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;
        }
        Ok(())
    }

    async fn create_or_update(&self, scenario: &Scenario) -> StorageResult<()> {
        let data = serde_json::to_value(scenario)?;

        sqlx::query(
            "INSERT INTO scenarios (name, data, updated_at)
             VALUES ($1, $2, NOW())
             ON CONFLICT (name) DO UPDATE SET
                data = EXCLUDED.data,
                updated_at = NOW()",
        )
        .bind(&scenario.name)
        .bind(&data)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;

        Ok(())
    }
}

// === ContractStore ===

pub struct PostgresContractStore {
    pool: PgPool,
}

impl PostgresContractStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ContractStore for PostgresContractStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<Contract>> {
        let row: Option<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM contracts WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;

        match row {
            Some((data,)) => {
                let contract: Contract = serde_json::from_value(data)?;
                Ok(Some(contract))
            }
            None => Ok(None),
        }
    }

    async fn get_all(&self) -> StorageResult<Vec<Contract>> {
        let rows: Vec<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM contracts ORDER BY created_at DESC")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;

        let mut contracts = Vec::with_capacity(rows.len());
        for (data,) in rows {
            if let Ok(contract) = serde_json::from_value::<Contract>(data) {
                contracts.push(contract);
            }
        }
        Ok(contracts)
    }

    async fn insert(&self, contract: &Contract) -> StorageResult<()> {
        let data = serde_json::to_value(contract)?;

        sqlx::query(
            "INSERT INTO contracts (id, name, data, created_at)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (id) DO UPDATE SET
                name = EXCLUDED.name,
                data = EXCLUDED.data",
        )
        .bind(contract.id)
        .bind(&contract.name)
        .bind(&data)
        .bind(contract.created_at)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;

        Ok(())
    }

    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        let result = sqlx::query("DELETE FROM contracts WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|e| StorageError::Database(e.to_string()))?;

        Ok(result.rows_affected() > 0)
    }
}

// === Protocol stub stores (SSE / WebSocket / GraphQL / gRPC) ===
//
// JSONB blob keyed by id, with indexed columns for the lookup methods so they
// don't full-scan. Persisted in Postgres (previously these silently used
// in-memory storage and were lost on restart — MP-003).

async fn pg_json_get<T: serde::de::DeserializeOwned>(
    pool: &PgPool,
    table: &str,
    id: &Uuid,
) -> StorageResult<Option<T>> {
    let sql = format!("SELECT data FROM {} WHERE id = $1", table);
    let row: Option<(serde_json::Value,)> = sqlx::query_as(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;
    match row {
        Some((data,)) => Ok(Some(serde_json::from_value(data)?)),
        None => Ok(None),
    }
}

async fn pg_json_all<T: serde::de::DeserializeOwned>(
    pool: &PgPool,
    table: &str,
) -> StorageResult<Vec<T>> {
    let sql = format!("SELECT data FROM {} ORDER BY created_at", table);
    let rows: Vec<(serde_json::Value,)> = sqlx::query_as(&sql)
        .fetch_all(pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;
    let mut items = Vec::with_capacity(rows.len());
    for (d,) in rows {
        match serde_json::from_value(d) {
            Ok(v) => items.push(v),
            // Don't silently drop a corrupt row — log it (MP-034).
            Err(e) => tracing::warn!("Skipping unparseable {} row: {}", table, e),
        }
    }
    Ok(items)
}

async fn pg_json_delete(pool: &PgPool, table: &str, id: &Uuid) -> StorageResult<bool> {
    let sql = format!("DELETE FROM {} WHERE id = $1", table);
    let result = sqlx::query(&sql)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;
    Ok(result.rows_affected() > 0)
}

async fn pg_json_clear(pool: &PgPool, table: &str) -> StorageResult<()> {
    let sql = format!("DELETE FROM {}", table);
    sqlx::query(&sql)
        .execute(pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;
    Ok(())
}

/// All path prefixes a WebSocket stub could match (the path itself and each
/// ancestor segment), so a prefix match becomes an indexable `= ANY(...)` query.
fn ancestor_paths(path: &str) -> Vec<String> {
    let mut out = vec![path.to_string()];
    let mut cur = path;
    while let Some(idx) = cur.rfind('/') {
        let parent = &cur[..idx];
        if parent.is_empty() {
            break;
        }
        out.push(parent.to_string());
        cur = parent;
    }
    out
}

pub struct PostgresSseStubStore {
    pool: PgPool,
}

impl PostgresSseStubStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SseStubStore for PostgresSseStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<SseStub>> {
        pg_json_get(&self.pool, "sse_stubs", id).await
    }
    async fn get_all(&self) -> StorageResult<Vec<SseStub>> {
        pg_json_all(&self.pool, "sse_stubs").await
    }
    async fn insert(&self, stub: &SseStub) -> StorageResult<()> {
        let data = serde_json::to_value(stub)?;
        sqlx::query(
            "INSERT INTO sse_stubs (id, url_path, data) VALUES ($1, $2, $3)
             ON CONFLICT (id) DO UPDATE SET url_path = EXCLUDED.url_path, data = EXCLUDED.data",
        )
        .bind(stub.id)
        .bind(&stub.url_pattern)
        .bind(&data)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    }
    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        pg_json_delete(&self.pool, "sse_stubs", id).await
    }
    async fn find_by_url(&self, url: &str) -> StorageResult<Vec<SseStub>> {
        let rows: Vec<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM sse_stubs WHERE url_path = $1")
                .bind(url)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(rows
            .into_iter()
            .filter_map(|(d,)| serde_json::from_value(d).ok())
            .collect())
    }
    async fn clear(&self) -> StorageResult<()> {
        pg_json_clear(&self.pool, "sse_stubs").await
    }
}

pub struct PostgresWebSocketStubStore {
    pool: PgPool,
}

impl PostgresWebSocketStubStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl WebSocketStubStore for PostgresWebSocketStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<WebSocketStub>> {
        pg_json_get(&self.pool, "websocket_stubs", id).await
    }
    async fn get_all(&self) -> StorageResult<Vec<WebSocketStub>> {
        pg_json_all(&self.pool, "websocket_stubs").await
    }
    async fn insert(&self, stub: &WebSocketStub) -> StorageResult<()> {
        let data = serde_json::to_value(stub)?;
        sqlx::query(
            "INSERT INTO websocket_stubs (id, url_path, data) VALUES ($1, $2, $3)
             ON CONFLICT (id) DO UPDATE SET url_path = EXCLUDED.url_path, data = EXCLUDED.data",
        )
        .bind(stub.id)
        .bind(&stub.url_pattern)
        .bind(&data)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    }
    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        pg_json_delete(&self.pool, "websocket_stubs", id).await
    }
    async fn find_by_url(&self, url: &str) -> StorageResult<Vec<WebSocketStub>> {
        // Indexed lookup: query the path plus its ancestors (the prefix rule
        // encoded by matches_url) via `url_path = ANY(...)` instead of scanning
        // the whole table (MP-033). matches_url is re-applied defensively.
        let ancestors = ancestor_paths(url);
        let rows: Vec<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM websocket_stubs WHERE url_path = ANY($1)")
                .bind(&ancestors)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;
        let stubs: Vec<WebSocketStub> = rows
            .into_iter()
            .filter_map(|(d,)| serde_json::from_value(d).ok())
            .collect();
        Ok(stubs.into_iter().filter(|s| s.matches_url(url)).collect())
    }
    async fn clear(&self) -> StorageResult<()> {
        pg_json_clear(&self.pool, "websocket_stubs").await
    }
}

pub struct PostgresGraphqlStubStore {
    pool: PgPool,
}

impl PostgresGraphqlStubStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl GraphqlStubStore for PostgresGraphqlStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<GraphqlStub>> {
        pg_json_get(&self.pool, "graphql_stubs", id).await
    }
    async fn get_all(&self) -> StorageResult<Vec<GraphqlStub>> {
        pg_json_all(&self.pool, "graphql_stubs").await
    }
    async fn insert(&self, stub: &GraphqlStub) -> StorageResult<()> {
        let data = serde_json::to_value(stub)?;
        sqlx::query(
            "INSERT INTO graphql_stubs (id, data) VALUES ($1, $2)
             ON CONFLICT (id) DO UPDATE SET data = EXCLUDED.data",
        )
        .bind(stub.id)
        .bind(&data)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    }
    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        pg_json_delete(&self.pool, "graphql_stubs", id).await
    }
    async fn clear(&self) -> StorageResult<()> {
        pg_json_clear(&self.pool, "graphql_stubs").await
    }
}

pub struct PostgresGrpcStubStore {
    pool: PgPool,
}

impl PostgresGrpcStubStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl GrpcStubStore for PostgresGrpcStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<GrpcStub>> {
        pg_json_get(&self.pool, "grpc_stubs", id).await
    }
    async fn get_all(&self) -> StorageResult<Vec<GrpcStub>> {
        pg_json_all(&self.pool, "grpc_stubs").await
    }
    async fn insert(&self, stub: &GrpcStub) -> StorageResult<()> {
        let data = serde_json::to_value(stub)?;
        sqlx::query(
            "INSERT INTO grpc_stubs (id, service, method, data) VALUES ($1, $2, $3, $4)
             ON CONFLICT (id) DO UPDATE SET service = EXCLUDED.service, method = EXCLUDED.method, data = EXCLUDED.data",
        )
        .bind(stub.id)
        .bind(&stub.service)
        .bind(&stub.method)
        .bind(&data)
        .execute(&self.pool)
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    }
    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        pg_json_delete(&self.pool, "grpc_stubs", id).await
    }
    async fn find_by_service_method(
        &self,
        service: &str,
        method: &str,
    ) -> StorageResult<Vec<GrpcStub>> {
        let rows: Vec<(serde_json::Value,)> =
            sqlx::query_as("SELECT data FROM grpc_stubs WHERE service = $1 AND method = $2")
                .bind(service)
                .bind(method)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(rows
            .into_iter()
            .filter_map(|(d,)| serde_json::from_value(d).ok())
            .collect())
    }
    async fn clear(&self) -> StorageResult<()> {
        pg_json_clear(&self.pool, "grpc_stubs").await
    }
}
