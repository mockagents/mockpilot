use async_trait::async_trait;
use chrono::{DateTime, Utc};
use mockpilot_core::journal::ServeEvent;
use mockpilot_core::scenario::Scenario;
use mockpilot_core::stub::graphql::GraphqlStub;
use mockpilot_core::stub::grpc::GrpcStub;
use mockpilot_core::stub::sse::SseStub;
use mockpilot_core::stub::websocket::WebSocketStub;
use mockpilot_core::stub::StubMapping;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::params;
use uuid::Uuid;

use mockpilot_core::contract::Contract;

use crate::traits::*;

pub(crate) type SqlitePool = Pool<SqliteConnectionManager>;

/// Create SQLite database with WAL mode and run migrations.
pub fn create_sqlite_storage(db_path: &str) -> Result<crate::Storage, StorageError> {
    let manager = SqliteConnectionManager::file(db_path);
    let pool = Pool::builder()
        .max_size(10)
        .build(manager)
        .map_err(|e| StorageError::Database(format!("Failed to create pool: {}", e)))?;

    // Enable WAL mode and run migrations
    {
        let conn = pool
            .get()
            .map_err(|e| StorageError::Database(e.to_string()))?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")
            .map_err(|e| StorageError::Database(e.to_string()))?;
        run_migrations(&conn)?;
    }

    Ok(crate::Storage {
        isolation: ResetIsolation::default(),
        reset_backend: ResetBackend::Sqlite(pool.clone()),
        stubs: Box::new(SqliteStubStore::new(pool.clone())),
        journal: Box::new(SqliteJournalStore::new(pool.clone())),
        scenarios: Box::new(SqliteScenarioStore::new(pool.clone())),
        contracts: Box::new(SqliteContractStore::new(pool.clone())),
        sse_stubs: Box::new(SqliteSseStubStore::new(pool.clone())),
        websocket_stubs: Box::new(SqliteWebSocketStubStore::new(pool.clone())),
        graphql_stubs: Box::new(SqliteGraphqlStubStore::new(pool.clone())),
        grpc_stubs: Box::new(SqliteGrpcStubStore::new(pool)),
    })
}

/// A failed statement (including malformed scenario data) rolls back every
/// deletion. IMMEDIATE prevents another SQLite writer from interleaving.
pub(crate) async fn reset_stores(pool: SqlitePool) -> StorageResult<()> {
    tokio::task::spawn_blocking(move || {
        let db_error = |e: rusqlite::Error| StorageError::Database(e.to_string());
        let mut conn = pool.get().map_err(|e| StorageError::Database(e.to_string()))?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_error)?;
        tx.execute_batch(
            "DELETE FROM contracts;
             DELETE FROM stubs;
             DELETE FROM journal;
             DELETE FROM sse_stubs;
             DELETE FROM websocket_stubs;
             DELETE FROM graphql_stubs;
             DELETE FROM grpc_stubs;",
        ).map_err(db_error)?;
        let rows: Vec<(String, String)> = {
            let mut stmt = tx.prepare("SELECT name, scenario_json FROM scenarios").map_err(db_error)?;
            let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).map_err(db_error)?;
            rows.collect::<Result<_, _>>().map_err(db_error)?
        };
        for (name, json) in rows {
            let mut scenario: Scenario = serde_json::from_str(&json)?;
            scenario.reset();
            tx.execute(
                "UPDATE scenarios SET scenario_json = ?1, current_state = ?2, last_transition_at = ?3 WHERE name = ?4",
                params![serde_json::to_string(&scenario)?, Scenario::STARTED,
                    scenario.last_transition_at.map(|ts| ts.to_rfc3339()), name],
            ).map_err(db_error)?;
        }
        tx.commit().map_err(db_error)
    })
    .await
    .map_err(|e| StorageError::Database(e.to_string()))?
}

fn run_migrations(conn: &rusqlite::Connection) -> Result<(), StorageError> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS stubs (
            id TEXT PRIMARY KEY,
            name TEXT,
            priority INTEGER NOT NULL DEFAULT 5,
            request_json TEXT NOT NULL,
            response_json TEXT NOT NULL,
            scenario_json TEXT,
            metadata_json TEXT DEFAULT '{}',
            persistent INTEGER NOT NULL DEFAULT 1,
            insertion_index INTEGER NOT NULL DEFAULT 0,
            hit_count INTEGER NOT NULL DEFAULT 0,
            last_hit_at TEXT,
            url_path TEXT,
            method TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_stubs_url_path ON stubs(url_path);
        CREATE INDEX IF NOT EXISTS idx_stubs_method ON stubs(method);
        CREATE INDEX IF NOT EXISTS idx_stubs_priority ON stubs(priority, insertion_index);

        CREATE TABLE IF NOT EXISTS journal (
            id TEXT PRIMARY KEY,
            stub_id TEXT,
            was_matched INTEGER NOT NULL DEFAULT 0,
            request_json TEXT NOT NULL,
            response_json TEXT,
            match_result_json TEXT,
            request_url TEXT NOT NULL,
            request_method TEXT NOT NULL,
            timestamp TEXT NOT NULL,
            duration_ms INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_journal_timestamp ON journal(timestamp);
        CREATE INDEX IF NOT EXISTS idx_journal_stub_id ON journal(stub_id);
        CREATE INDEX IF NOT EXISTS idx_journal_url ON journal(request_url);
        CREATE INDEX IF NOT EXISTS idx_journal_matched ON journal(was_matched);

        CREATE TABLE IF NOT EXISTS scenarios (
            name TEXT PRIMARY KEY,
            scenario_json TEXT NOT NULL,
            current_state TEXT NOT NULL DEFAULT 'Started',
            namespace TEXT,
            last_transition_at TEXT,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS contracts (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            data TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_contracts_name ON contracts(name);

        CREATE TABLE IF NOT EXISTS sse_stubs (id TEXT PRIMARY KEY, url_path TEXT, data TEXT NOT NULL, created_at TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS websocket_stubs (id TEXT PRIMARY KEY, url_path TEXT, data TEXT NOT NULL, created_at TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS graphql_stubs (id TEXT PRIMARY KEY, data TEXT NOT NULL, created_at TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS grpc_stubs (id TEXT PRIMARY KEY, service TEXT, method TEXT, data TEXT NOT NULL, created_at TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS idx_sse_stubs_url ON sse_stubs(url_path);
        CREATE INDEX IF NOT EXISTS idx_websocket_stubs_url ON websocket_stubs(url_path);
        CREATE INDEX IF NOT EXISTS idx_grpc_stubs_svc_method ON grpc_stubs(service, method);
        ",
    )
    .map_err(|e| StorageError::Database(format!("Migration failed: {}", e)))?;

    // Best-effort column additions for databases created before the indexed
    // columns existed. Duplicate-column errors are expected and ignored.
    for stmt in [
        "ALTER TABLE sse_stubs ADD COLUMN url_path TEXT",
        "ALTER TABLE websocket_stubs ADD COLUMN url_path TEXT",
        "ALTER TABLE grpc_stubs ADD COLUMN service TEXT",
        "ALTER TABLE grpc_stubs ADD COLUMN method TEXT",
    ] {
        let _ = conn.execute(stmt, []);
    }

    Ok(())
}

// === StubStore ===

pub struct SqliteStubStore {
    pool: SqlitePool,
}

impl SqliteStubStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl StubStore for SqliteStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<StubMapping>> {
        let pool = self.pool.clone();
        let id = id.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let mut stmt = conn
                .prepare("SELECT request_json, response_json, id, name, priority, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, created_at, updated_at FROM stubs WHERE id = ?1")
                .map_err(|e| StorageError::Database(e.to_string()))?;

            let result = stmt.query_row(params![id], |row| {
                let request_json: String = row.get(0)?;
                let response_json: String = row.get(1)?;
                let id_str: String = row.get(2)?;
                let name: Option<String> = row.get(3)?;
                let priority: i32 = row.get(4)?;
                let scenario_json: Option<String> = row.get(5)?;
                let metadata_json: String = row.get(6)?;
                let persistent: bool = row.get(7)?;
                let insertion_index: i64 = row.get(8)?;
                let hit_count: i64 = row.get(9)?;
                let last_hit_at: Option<String> = row.get(10)?;
                let created_at: String = row.get(11)?;
                let updated_at: String = row.get(12)?;

                Ok((id_str, name, priority, request_json, response_json, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, created_at, updated_at))
            }).optional().map_err(|e| StorageError::Database(e.to_string()))?;

            match result {
                Some((id_str, name, priority, request_json, response_json, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, created_at, updated_at)) => {
                    let stub = StubMapping {
                        id: Uuid::parse_str(&id_str).unwrap_or_default(),
                        name,
                        priority,
                        request: serde_json::from_str(&request_json)?,
                        response: serde_json::from_str(&response_json)?,
                        scenario: scenario_json.and_then(|s| serde_json::from_str(&s).ok()),
                        metadata: serde_json::from_str(&metadata_json).unwrap_or_default(),
                        persistent,
                        insertion_index: insertion_index as u64,
                        hit_count: hit_count as u64,
                        last_hit_at: last_hit_at.and_then(|s| s.parse().ok()),
                        created_at: created_at.parse().unwrap_or_else(|_| Utc::now()),
                        updated_at: updated_at.parse().unwrap_or_else(|_| Utc::now()),
                    };
                    Ok(Some(stub))
                }
                None => Ok(None),
            }
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn get_all(&self) -> StorageResult<Vec<StubMapping>> {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let mut stmt = conn
                .prepare("SELECT request_json, response_json, id, name, priority, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, created_at, updated_at FROM stubs ORDER BY priority, insertion_index")
                .map_err(|e| StorageError::Database(e.to_string()))?;

            let stubs = stmt
                .query_map([], |row| {
                    let request_json: String = row.get(0)?;
                    let response_json: String = row.get(1)?;
                    let id_str: String = row.get(2)?;
                    let name: Option<String> = row.get(3)?;
                    let priority: i32 = row.get(4)?;
                    let scenario_json: Option<String> = row.get(5)?;
                    let metadata_json: String = row.get(6)?;
                    let persistent: bool = row.get(7)?;
                    let insertion_index: i64 = row.get(8)?;
                    let hit_count: i64 = row.get(9)?;
                    let last_hit_at: Option<String> = row.get(10)?;
                    let created_at: String = row.get(11)?;
                    let updated_at: String = row.get(12)?;
                    Ok((id_str, name, priority, request_json, response_json, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, created_at, updated_at))
                })
                .map_err(|e| StorageError::Database(e.to_string()))?
                .filter_map(|r| r.ok())
                .filter_map(|(id_str, name, priority, request_json, response_json, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, created_at, updated_at)| {
                    // Build the stub, logging (not silently dropping) any row
                    // whose id or JSON columns fail to parse — MP-019/MP-020.
                    let parsed = (|| -> Option<StubMapping> {
                        Some(StubMapping {
                            id: Uuid::parse_str(&id_str).ok()?,
                            name,
                            priority,
                            request: serde_json::from_str(&request_json).ok()?,
                            response: serde_json::from_str(&response_json).ok()?,
                            scenario: scenario_json.and_then(|s| serde_json::from_str(&s).ok()),
                            metadata: serde_json::from_str(&metadata_json).unwrap_or_default(),
                            persistent,
                            insertion_index: insertion_index as u64,
                            hit_count: hit_count as u64,
                            last_hit_at: last_hit_at.and_then(|s| s.parse().ok()),
                            created_at: created_at.parse().unwrap_or_else(|_| Utc::now()),
                            updated_at: updated_at.parse().unwrap_or_else(|_| Utc::now()),
                        })
                    })();
                    if parsed.is_none() {
                        tracing::warn!("Skipping unparseable stub row (id={})", id_str);
                    }
                    parsed
                })
                .collect();

            Ok(stubs)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn get_by_ids(&self, ids: &[Uuid]) -> StorageResult<Vec<StubMapping>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let pool = self.pool.clone();
        let id_strs: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let placeholders: Vec<String> =
                (1..=id_strs.len()).map(|i| format!("?{}", i)).collect();
            let sql = format!(
                "SELECT request_json, response_json, id, name, priority, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, created_at, updated_at FROM stubs WHERE id IN ({}) ORDER BY priority, insertion_index",
                placeholders.join(", ")
            );
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let stubs = stmt
                .query_map(rusqlite::params_from_iter(id_strs.iter()), |row| {
                    let request_json: String = row.get(0)?;
                    let response_json: String = row.get(1)?;
                    let id_str: String = row.get(2)?;
                    let name: Option<String> = row.get(3)?;
                    let priority: i32 = row.get(4)?;
                    let scenario_json: Option<String> = row.get(5)?;
                    let metadata_json: String = row.get(6)?;
                    let persistent: bool = row.get(7)?;
                    let insertion_index: i64 = row.get(8)?;
                    let hit_count: i64 = row.get(9)?;
                    let last_hit_at: Option<String> = row.get(10)?;
                    let created_at: String = row.get(11)?;
                    let updated_at: String = row.get(12)?;
                    Ok((id_str, name, priority, request_json, response_json, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, created_at, updated_at))
                })
                .map_err(|e| StorageError::Database(e.to_string()))?
                .filter_map(|r| r.ok())
                .filter_map(|(id_str, name, priority, request_json, response_json, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, created_at, updated_at)| {
                    let parsed = (|| -> Option<StubMapping> {
                        Some(StubMapping {
                            id: Uuid::parse_str(&id_str).ok()?,
                            name,
                            priority,
                            request: serde_json::from_str(&request_json).ok()?,
                            response: serde_json::from_str(&response_json).ok()?,
                            scenario: scenario_json.and_then(|s| serde_json::from_str(&s).ok()),
                            metadata: serde_json::from_str(&metadata_json).unwrap_or_default(),
                            persistent,
                            insertion_index: insertion_index as u64,
                            hit_count: hit_count as u64,
                            last_hit_at: last_hit_at.and_then(|s| s.parse().ok()),
                            created_at: created_at.parse().unwrap_or_else(|_| Utc::now()),
                            updated_at: updated_at.parse().unwrap_or_else(|_| Utc::now()),
                        })
                    })();
                    if parsed.is_none() {
                        tracing::warn!("Skipping unparseable stub row (id={})", id_str);
                    }
                    parsed
                })
                .collect();
            Ok(stubs)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn insert(&self, stub: &StubMapping) -> StorageResult<()> {
        let pool = self.pool.clone();
        let stub = stub.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let url_path = stub.request.url.static_path().map(|s| s.to_string());
            let method = stub.request.method.map(|m| m.to_string());

            // Propagate serialization failures instead of silently storing "" —
            // an empty string would later fail to deserialize and the stub would
            // vanish despite a successful (201) create.
            let request_json = serde_json::to_string(&stub.request)?;
            let response_json = serde_json::to_string(&stub.response)?;
            let scenario_json = stub.scenario.as_ref().map(serde_json::to_string).transpose()?;
            let metadata_json = serde_json::to_string(&stub.metadata)?;

            conn.execute(
                "INSERT OR REPLACE INTO stubs (id, name, priority, request_json, response_json, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, url_path, method, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    stub.id.to_string(),
                    stub.name,
                    stub.priority,
                    request_json,
                    response_json,
                    scenario_json,
                    metadata_json,
                    stub.persistent,
                    stub.insertion_index as i64,
                    stub.hit_count as i64,
                    stub.last_hit_at.map(|t| t.to_rfc3339()),
                    url_path,
                    method,
                    stub.created_at.to_rfc3339(),
                    stub.updated_at.to_rfc3339(),
                ],
            )
            .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(())
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn update(&self, stub: &StubMapping) -> StorageResult<()> {
        self.insert(stub).await
    }

    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        let pool = self.pool.clone();
        let id = id.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let rows = conn
                .execute("DELETE FROM stubs WHERE id = ?1", params![id])
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(rows > 0)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn clear(&self) -> StorageResult<()> {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            conn.execute("DELETE FROM stubs", [])
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(())
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn count(&self) -> StorageResult<u64> {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM stubs", [], |row| row.get(0))
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(count as u64)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn insert_batch(&self, stubs: &[StubMapping]) -> StorageResult<()> {
        let pool = self.pool.clone();
        let stubs = stubs.to_vec();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let tx = conn
                .transaction()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            for stub in &stubs {
                let url_path = stub.request.url.static_path().map(|s| s.to_string());
                let method = stub.request.method.map(|m| m.to_string());
                let request_json = serde_json::to_string(&stub.request)?;
                let response_json = serde_json::to_string(&stub.response)?;
                let scenario_json = stub.scenario.as_ref().map(serde_json::to_string).transpose()?;
                let metadata_json = serde_json::to_string(&stub.metadata)?;
                tx.execute(
                    "INSERT OR REPLACE INTO stubs (id, name, priority, request_json, response_json, scenario_json, metadata_json, persistent, insertion_index, hit_count, last_hit_at, url_path, method, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                    params![
                        stub.id.to_string(),
                        stub.name,
                        stub.priority,
                        request_json,
                        response_json,
                        scenario_json,
                        metadata_json,
                        stub.persistent,
                        stub.insertion_index as i64,
                        stub.hit_count as i64,
                        stub.last_hit_at.map(|t| t.to_rfc3339()),
                        url_path,
                        method,
                        stub.created_at.to_rfc3339(),
                        stub.updated_at.to_rfc3339(),
                    ],
                )
                .map_err(|e| StorageError::Database(e.to_string()))?;
            }
            tx.commit()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(())
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn delete_batch(&self, ids: &[Uuid]) -> StorageResult<u64> {
        let pool = self.pool.clone();
        let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let tx = conn
                .transaction()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let mut deleted = 0u64;
            for id in &ids {
                let rows = tx
                    .execute("DELETE FROM stubs WHERE id = ?1", params![id])
                    .map_err(|e| StorageError::Database(e.to_string()))?;
                deleted += rows as u64;
            }
            tx.commit()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(deleted)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }
}

// === JournalStore ===

pub struct SqliteJournalStore {
    pool: SqlitePool,
}

impl SqliteJournalStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl JournalStore for SqliteJournalStore {
    async fn add(&self, event: &ServeEvent) -> StorageResult<()> {
        let pool = self.pool.clone();
        let event = event.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let request_json = serde_json::to_string(&event.request)?;
            let response_json = event.response.as_ref().map(serde_json::to_string).transpose()?;
            let match_result_json = event.match_result.as_ref().map(serde_json::to_string).transpose()?;
            conn.execute(
                "INSERT INTO journal (id, stub_id, was_matched, request_json, response_json, match_result_json, request_url, request_method, timestamp, duration_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    event.id.to_string(),
                    event.stub_id.map(|id| id.to_string()),
                    event.was_matched,
                    request_json,
                    response_json,
                    match_result_json,
                    event.request.url,
                    event.request.method,
                    event.timestamp.to_rfc3339(),
                    event.duration_ms.map(|d| d as i64),
                ],
            )
            .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(())
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn get(&self, id: &Uuid) -> StorageResult<Option<ServeEvent>> {
        let pool = self.pool.clone();
        let id = id.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let mut stmt = conn
                .prepare("SELECT id, stub_id, was_matched, request_json, response_json, match_result_json, timestamp, duration_ms FROM journal WHERE id = ?1")
                .map_err(|e| StorageError::Database(e.to_string()))?;

            let result = stmt
                .query_row(params![id], |row| {
                    Ok(row_to_serve_event(row))
                })
                .optional()
                .map_err(|e| StorageError::Database(e.to_string()))?;

            match result {
                Some(Ok(event)) => Ok(Some(event)),
                Some(Err(e)) => Err(e),
                None => Ok(None),
            }
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn get_recent(&self, limit: u64, offset: u64) -> StorageResult<Vec<ServeEvent>> {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let mut stmt = conn
                .prepare("SELECT id, stub_id, was_matched, request_json, response_json, match_result_json, timestamp, duration_ms FROM journal ORDER BY timestamp DESC LIMIT ?1 OFFSET ?2")
                .map_err(|e| StorageError::Database(e.to_string()))?;

            let events: Vec<ServeEvent> = stmt
                .query_map(params![limit as i64, offset as i64], |row| {
                    Ok(row_to_serve_event(row))
                })
                .map_err(|e| StorageError::Database(e.to_string()))?
                .filter_map(|r| r.ok())
                .filter_map(|r| r.ok())
                .collect();

            Ok(events)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn count(&self) -> StorageResult<u64> {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM journal", [], |row| row.get(0))
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(count as u64)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn clear(&self) -> StorageResult<()> {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            conn.execute("DELETE FROM journal", [])
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(())
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn find_by_url(&self, url_pattern: &str) -> StorageResult<Vec<ServeEvent>> {
        let pool = self.pool.clone();
        let pattern = format!("%{}%", url_pattern);
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let mut stmt = conn
                .prepare("SELECT id, stub_id, was_matched, request_json, response_json, match_result_json, timestamp, duration_ms FROM journal WHERE request_url LIKE ?1 ORDER BY timestamp DESC")
                .map_err(|e| StorageError::Database(e.to_string()))?;

            let events: Vec<ServeEvent> = stmt
                .query_map(params![pattern], |row| Ok(row_to_serve_event(row)))
                .map_err(|e| StorageError::Database(e.to_string()))?
                .filter_map(|r| r.ok())
                .filter_map(|r| r.ok())
                .collect();

            Ok(events)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn find_by_stub_id(&self, stub_id: &Uuid) -> StorageResult<Vec<ServeEvent>> {
        let pool = self.pool.clone();
        let stub_id = stub_id.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let mut stmt = conn
                .prepare("SELECT id, stub_id, was_matched, request_json, response_json, match_result_json, timestamp, duration_ms FROM journal WHERE stub_id = ?1 ORDER BY timestamp DESC")
                .map_err(|e| StorageError::Database(e.to_string()))?;

            let events: Vec<ServeEvent> = stmt
                .query_map(params![stub_id], |row| Ok(row_to_serve_event(row)))
                .map_err(|e| StorageError::Database(e.to_string()))?
                .filter_map(|r| r.ok())
                .filter_map(|r| r.ok())
                .collect();

            Ok(events)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn find_by_time_range(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> StorageResult<Vec<ServeEvent>> {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let mut stmt = conn
                .prepare("SELECT id, stub_id, was_matched, request_json, response_json, match_result_json, timestamp, duration_ms FROM journal WHERE timestamp >= ?1 AND timestamp <= ?2 ORDER BY timestamp DESC")
                .map_err(|e| StorageError::Database(e.to_string()))?;

            let events: Vec<ServeEvent> = stmt
                .query_map(params![from.to_rfc3339(), to.to_rfc3339()], |row| {
                    Ok(row_to_serve_event(row))
                })
                .map_err(|e| StorageError::Database(e.to_string()))?
                .filter_map(|r| r.ok())
                .filter_map(|r| r.ok())
                .collect();

            Ok(events)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn evict_oldest(&self, max_entries: u64) -> StorageResult<u64> {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let deleted = conn
                .execute(
                    "DELETE FROM journal WHERE id IN (SELECT id FROM journal ORDER BY timestamp ASC LIMIT MAX(0, (SELECT COUNT(*) FROM journal) - ?1))",
                    params![max_entries as i64],
                )
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(deleted as u64)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }
}

fn row_to_serve_event(row: &rusqlite::Row<'_>) -> Result<ServeEvent, StorageError> {
    let id_str: String = row
        .get(0)
        .map_err(|e| StorageError::Database(e.to_string()))?;
    let stub_id_str: Option<String> = row
        .get(1)
        .map_err(|e| StorageError::Database(e.to_string()))?;
    let was_matched: bool = row
        .get(2)
        .map_err(|e| StorageError::Database(e.to_string()))?;
    let request_json: String = row
        .get(3)
        .map_err(|e| StorageError::Database(e.to_string()))?;
    let response_json: Option<String> = row
        .get(4)
        .map_err(|e| StorageError::Database(e.to_string()))?;
    let match_result_json: Option<String> = row
        .get(5)
        .map_err(|e| StorageError::Database(e.to_string()))?;
    let timestamp_str: String = row
        .get(6)
        .map_err(|e| StorageError::Database(e.to_string()))?;
    let duration_ms: Option<i64> = row
        .get(7)
        .map_err(|e| StorageError::Database(e.to_string()))?;

    // Propagate (rather than silently substitute a nil UUID) so a corrupt id is
    // surfaced as an error and the row is skipped by callers — MP-032.
    let id = Uuid::parse_str(&id_str)
        .map_err(|e| StorageError::Database(format!("Invalid journal id '{}': {}", id_str, e)))?;
    Ok(ServeEvent {
        id,
        stub_id: stub_id_str.and_then(|s| Uuid::parse_str(&s).ok()),
        was_matched,
        request: serde_json::from_str(&request_json)?,
        response: response_json.and_then(|s| serde_json::from_str(&s).ok()),
        match_result: match_result_json.and_then(|s| serde_json::from_str(&s).ok()),
        timestamp: timestamp_str.parse().unwrap_or_else(|_| Utc::now()),
        duration_ms: duration_ms.map(|d| d as u64),
    })
}

// === ScenarioStore ===

pub struct SqliteScenarioStore {
    pool: SqlitePool,
}

impl SqliteScenarioStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ScenarioStore for SqliteScenarioStore {
    async fn get(&self, name: &str) -> StorageResult<Option<Scenario>> {
        let pool = self.pool.clone();
        let name = name.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let result: Option<String> = conn
                .query_row(
                    "SELECT scenario_json FROM scenarios WHERE name = ?1",
                    params![name],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| StorageError::Database(e.to_string()))?;

            match result {
                Some(json) => Ok(Some(serde_json::from_str(&json)?)),
                None => Ok(None),
            }
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn get_all(&self) -> StorageResult<Vec<Scenario>> {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let mut stmt = conn
                .prepare("SELECT scenario_json FROM scenarios")
                .map_err(|e| StorageError::Database(e.to_string()))?;

            let scenarios: Vec<Scenario> = stmt
                .query_map([], |row| {
                    let json: String = row.get(0)?;
                    Ok(json)
                })
                .map_err(|e| StorageError::Database(e.to_string()))?
                .filter_map(|r| r.ok())
                .filter_map(|json| serde_json::from_str(&json).ok())
                .collect();

            Ok(scenarios)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn set_state(&self, name: &str, state: &str) -> StorageResult<()> {
        let pool = self.pool.clone();
        let name = name.to_string();
        let state = state.to_string();
        let now = Utc::now().to_rfc3339();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;

            // Serialize concurrent writers with an IMMEDIATE transaction so the
            // SELECT-then-UPDATE can't interleave and lose a transition.
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| StorageError::Database(e.to_string()))?;

            let json: Option<String> = tx
                .query_row(
                    "SELECT scenario_json FROM scenarios WHERE name = ?1",
                    params![name],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| StorageError::Database(e.to_string()))?;

            if let Some(json) = json {
                if let Ok(mut scenario) = serde_json::from_str::<Scenario>(&json) {
                    scenario.transition_to(&state);
                    let updated_json = serde_json::to_string(&scenario)?;
                    tx.execute(
                        "UPDATE scenarios SET scenario_json = ?1, current_state = ?2, last_transition_at = ?3 WHERE name = ?4",
                        params![updated_json, state, now, name],
                    )
                    .map_err(|e| StorageError::Database(e.to_string()))?;
                }
            }
            tx.commit()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(())
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn reset(&self, name: &str) -> StorageResult<()> {
        self.set_state(name, Scenario::STARTED).await
    }

    async fn reset_all(&self) -> StorageResult<()> {
        let pool = self.pool.clone();
        let now = Utc::now().to_rfc3339();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let tx = conn
                .transaction()
                .map_err(|e| StorageError::Database(e.to_string()))?;

            // Collect first so the prepared statement is dropped before we write.
            let rows: Vec<(String, String)> = {
                let mut stmt = tx
                    .prepare("SELECT name, scenario_json FROM scenarios")
                    .map_err(|e| StorageError::Database(e.to_string()))?;
                let collected = stmt
                    .query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })
                    .map_err(|e| StorageError::Database(e.to_string()))?
                    .filter_map(|r| r.ok())
                    .collect();
                collected
            };

            // Reset the JSON blob too, not just the column — otherwise get()
            // (which deserializes the blob) keeps returning the old state.
            for (name, json) in rows {
                if let Ok(mut scenario) = serde_json::from_str::<Scenario>(&json) {
                    scenario.transition_to(Scenario::STARTED);
                    let updated_json = serde_json::to_string(&scenario)?;
                    tx.execute(
                        "UPDATE scenarios SET scenario_json = ?1, current_state = 'Started', last_transition_at = ?2 WHERE name = ?3",
                        params![updated_json, now, name],
                    )
                    .map_err(|e| StorageError::Database(e.to_string()))?;
                } else {
                    tx.execute(
                        "UPDATE scenarios SET current_state = 'Started', last_transition_at = ?1 WHERE name = ?2",
                        params![now, name],
                    )
                    .map_err(|e| StorageError::Database(e.to_string()))?;
                }
            }

            tx.commit()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(())
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn create_or_update(&self, scenario: &Scenario) -> StorageResult<()> {
        let pool = self.pool.clone();
        let scenario = scenario.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let json = serde_json::to_string(&scenario)?;
            conn.execute(
                "INSERT OR REPLACE INTO scenarios (name, scenario_json, current_state, namespace, last_transition_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    scenario.name,
                    json,
                    scenario.current_state,
                    scenario.namespace,
                    scenario.last_transition_at.map(|t| t.to_rfc3339()),
                    scenario.created_at.to_rfc3339(),
                ],
            )
            .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(())
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }
}

// === ContractStore ===

pub struct SqliteContractStore {
    pool: SqlitePool,
}

impl SqliteContractStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ContractStore for SqliteContractStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<Contract>> {
        let pool = self.pool.clone();
        let id = id.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let result: Option<String> = conn
                .query_row(
                    "SELECT data FROM contracts WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| StorageError::Database(e.to_string()))?;

            match result {
                Some(json) => Ok(Some(serde_json::from_str(&json)?)),
                None => Ok(None),
            }
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn get_all(&self) -> StorageResult<Vec<Contract>> {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let mut stmt = conn
                .prepare("SELECT data FROM contracts ORDER BY created_at DESC")
                .map_err(|e| StorageError::Database(e.to_string()))?;

            let contracts: Vec<Contract> = stmt
                .query_map([], |row| {
                    let json: String = row.get(0)?;
                    Ok(json)
                })
                .map_err(|e| StorageError::Database(e.to_string()))?
                .filter_map(|r| r.ok())
                .filter_map(|json| serde_json::from_str(&json).ok())
                .collect();

            Ok(contracts)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn insert(&self, contract: &Contract) -> StorageResult<()> {
        let pool = self.pool.clone();
        let contract = contract.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let json = serde_json::to_string(&contract)?;
            conn.execute(
                "INSERT OR REPLACE INTO contracts (id, name, data, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![
                    contract.id.to_string(),
                    contract.name,
                    json,
                    contract.created_at.to_rfc3339(),
                ],
            )
            .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(())
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }

    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        let pool = self.pool.clone();
        let id = id.to_string();
        tokio::task::spawn_blocking(move || {
            let conn = pool
                .get()
                .map_err(|e| StorageError::Database(e.to_string()))?;
            let rows = conn
                .execute("DELETE FROM contracts WHERE id = ?1", params![id])
                .map_err(|e| StorageError::Database(e.to_string()))?;
            Ok(rows > 0)
        })
        .await
        .map_err(|e| StorageError::Database(e.to_string()))?
    }
}

// === JSON-blob helpers shared by the SSE/WebSocket/GraphQL/gRPC stub stores ===
//
// These stub types are stored as a single JSON `data` column keyed by id. The
// `table` argument is always a hardcoded string literal (no user input), so the
// `format!`-built SQL is not an injection vector.

async fn json_get<T: serde::de::DeserializeOwned + Send + 'static>(
    pool: &SqlitePool,
    table: &'static str,
    id: &Uuid,
) -> StorageResult<Option<T>> {
    let pool = pool.clone();
    let id = id.to_string();
    tokio::task::spawn_blocking(move || {
        let conn = pool
            .get()
            .map_err(|e| StorageError::Database(e.to_string()))?;
        let sql = format!("SELECT data FROM {} WHERE id = ?1", table);
        let result: Option<String> = conn
            .query_row(&sql, params![id], |row| row.get(0))
            .optional()
            .map_err(|e| StorageError::Database(e.to_string()))?;
        match result {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    })
    .await
    .map_err(|e| StorageError::Database(e.to_string()))?
}

async fn json_get_all<T: serde::de::DeserializeOwned + Send + 'static>(
    pool: &SqlitePool,
    table: &'static str,
) -> StorageResult<Vec<T>> {
    let pool = pool.clone();
    tokio::task::spawn_blocking(move || {
        let conn = pool
            .get()
            .map_err(|e| StorageError::Database(e.to_string()))?;
        let sql = format!("SELECT data FROM {} ORDER BY created_at", table);
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| StorageError::Database(e.to_string()))?;
        let items: Vec<T> = stmt
            .query_map([], |row| {
                let json: String = row.get(0)?;
                Ok(json)
            })
            .map_err(|e| StorageError::Database(e.to_string()))?
            .filter_map(|r| r.ok())
            .filter_map(|json| serde_json::from_str(&json).ok())
            .collect();
        Ok(items)
    })
    .await
    .map_err(|e| StorageError::Database(e.to_string()))?
}

async fn json_insert<T: serde::Serialize>(
    pool: &SqlitePool,
    table: &'static str,
    id: Uuid,
    value: &T,
) -> StorageResult<()> {
    let pool = pool.clone();
    // Serialize before moving into the blocking closure so `T` needn't be Send.
    let json = serde_json::to_string(value)?;
    let id = id.to_string();
    let now = Utc::now().to_rfc3339();
    tokio::task::spawn_blocking(move || {
        let conn = pool
            .get()
            .map_err(|e| StorageError::Database(e.to_string()))?;
        let sql = format!(
            "INSERT OR REPLACE INTO {} (id, data, created_at) VALUES (?1, ?2, ?3)",
            table
        );
        conn.execute(&sql, params![id, json, now])
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    })
    .await
    .map_err(|e| StorageError::Database(e.to_string()))?
}

async fn json_delete(pool: &SqlitePool, table: &'static str, id: &Uuid) -> StorageResult<bool> {
    let pool = pool.clone();
    let id = id.to_string();
    tokio::task::spawn_blocking(move || {
        let conn = pool
            .get()
            .map_err(|e| StorageError::Database(e.to_string()))?;
        let sql = format!("DELETE FROM {} WHERE id = ?1", table);
        let rows = conn
            .execute(&sql, params![id])
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(rows > 0)
    })
    .await
    .map_err(|e| StorageError::Database(e.to_string()))?
}

async fn json_clear(pool: &SqlitePool, table: &'static str) -> StorageResult<()> {
    let pool = pool.clone();
    tokio::task::spawn_blocking(move || {
        let conn = pool
            .get()
            .map_err(|e| StorageError::Database(e.to_string()))?;
        let sql = format!("DELETE FROM {}", table);
        conn.execute(&sql, [])
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    })
    .await
    .map_err(|e| StorageError::Database(e.to_string()))?
}

/// Insert a JSON-blob stub plus extra indexed text columns so lookups can use
/// an index instead of a full-table scan. Column order is `id, <extra…>, data,
/// created_at`. `table`/`extra_cols` are always literals (no injection vector).
async fn json_insert_with_cols<T: serde::Serialize>(
    pool: &SqlitePool,
    table: &'static str,
    extra_cols: &'static [&'static str],
    extra_vals: Vec<String>,
    id: Uuid,
    value: &T,
) -> StorageResult<()> {
    let pool = pool.clone();
    let json = serde_json::to_string(value)?;
    let id = id.to_string();
    let now = Utc::now().to_rfc3339();
    tokio::task::spawn_blocking(move || {
        let conn = pool
            .get()
            .map_err(|e| StorageError::Database(e.to_string()))?;
        let mut cols = vec!["id"];
        cols.extend_from_slice(extra_cols);
        cols.push("data");
        cols.push("created_at");
        let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{}", i)).collect();
        let sql = format!(
            "INSERT OR REPLACE INTO {} ({}) VALUES ({})",
            table,
            cols.join(", "),
            placeholders.join(", ")
        );
        let mut binds: Vec<String> = vec![id];
        binds.extend(extra_vals);
        binds.push(json);
        binds.push(now);
        conn.execute(&sql, rusqlite::params_from_iter(binds.iter()))
            .map_err(|e| StorageError::Database(e.to_string()))?;
        Ok(())
    })
    .await
    .map_err(|e| StorageError::Database(e.to_string()))?
}

/// Run a `SELECT data FROM …` query with bound string params and deserialize.
async fn json_query<T: serde::de::DeserializeOwned + Send + 'static>(
    pool: &SqlitePool,
    sql: String,
    binds: Vec<String>,
) -> StorageResult<Vec<T>> {
    let pool = pool.clone();
    tokio::task::spawn_blocking(move || {
        let conn = pool
            .get()
            .map_err(|e| StorageError::Database(e.to_string()))?;
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| StorageError::Database(e.to_string()))?;
        let items: Vec<T> = stmt
            .query_map(rusqlite::params_from_iter(binds.iter()), |row| {
                let json: String = row.get(0)?;
                Ok(json)
            })
            .map_err(|e| StorageError::Database(e.to_string()))?
            .filter_map(|r| r.ok())
            .filter_map(|json| serde_json::from_str(&json).ok())
            .collect();
        Ok(items)
    })
    .await
    .map_err(|e| StorageError::Database(e.to_string()))?
}

/// All path prefixes of `path` that a WebSocket stub could match: the path
/// itself and every ancestor segment (mirrors `WebSocketStub::matches_url`,
/// which matches an exact path or a parent prefix). Used to turn the prefix
/// match into an indexable `IN (…)` lookup.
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

// === SseStubStore ===

pub struct SqliteSseStubStore {
    pool: SqlitePool,
}

impl SqliteSseStubStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SseStubStore for SqliteSseStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<SseStub>> {
        json_get(&self.pool, "sse_stubs", id).await
    }
    async fn get_all(&self) -> StorageResult<Vec<SseStub>> {
        json_get_all(&self.pool, "sse_stubs").await
    }
    async fn insert(&self, stub: &SseStub) -> StorageResult<()> {
        json_insert_with_cols(
            &self.pool,
            "sse_stubs",
            &["url_path"],
            vec![stub.url_pattern.clone()],
            stub.id,
            stub,
        )
        .await
    }
    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        json_delete(&self.pool, "sse_stubs", id).await
    }
    async fn find_by_url(&self, url: &str) -> StorageResult<Vec<SseStub>> {
        // SSE matches an exact path — indexed equality lookup.
        json_query(
            &self.pool,
            "SELECT data FROM sse_stubs WHERE url_path = ?1".to_string(),
            vec![url.to_string()],
        )
        .await
    }
    async fn clear(&self) -> StorageResult<()> {
        json_clear(&self.pool, "sse_stubs").await
    }
}

// === WebSocketStubStore ===

pub struct SqliteWebSocketStubStore {
    pool: SqlitePool,
}

impl SqliteWebSocketStubStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl WebSocketStubStore for SqliteWebSocketStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<WebSocketStub>> {
        json_get(&self.pool, "websocket_stubs", id).await
    }
    async fn get_all(&self) -> StorageResult<Vec<WebSocketStub>> {
        json_get_all(&self.pool, "websocket_stubs").await
    }
    async fn insert(&self, stub: &WebSocketStub) -> StorageResult<()> {
        json_insert_with_cols(
            &self.pool,
            "websocket_stubs",
            &["url_path"],
            vec![stub.url_pattern.clone()],
            stub.id,
            stub,
        )
        .await
    }
    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        json_delete(&self.pool, "websocket_stubs", id).await
    }
    async fn find_by_url(&self, url: &str) -> StorageResult<Vec<WebSocketStub>> {
        // WebSocket matches an exact path or a parent prefix — query the path
        // plus its ancestors via an indexed IN(...) lookup. Re-apply matches_url
        // defensively (all returned rows already match by construction).
        let ancestors = ancestor_paths(url);
        let placeholders: Vec<String> = (1..=ancestors.len()).map(|i| format!("?{}", i)).collect();
        let sql = format!(
            "SELECT data FROM websocket_stubs WHERE url_path IN ({})",
            placeholders.join(", ")
        );
        let stubs: Vec<WebSocketStub> = json_query(&self.pool, sql, ancestors).await?;
        Ok(stubs.into_iter().filter(|s| s.matches_url(url)).collect())
    }
    async fn clear(&self) -> StorageResult<()> {
        json_clear(&self.pool, "websocket_stubs").await
    }
}

// === GraphqlStubStore ===

pub struct SqliteGraphqlStubStore {
    pool: SqlitePool,
}

impl SqliteGraphqlStubStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl GraphqlStubStore for SqliteGraphqlStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<GraphqlStub>> {
        json_get(&self.pool, "graphql_stubs", id).await
    }
    async fn get_all(&self) -> StorageResult<Vec<GraphqlStub>> {
        json_get_all(&self.pool, "graphql_stubs").await
    }
    async fn insert(&self, stub: &GraphqlStub) -> StorageResult<()> {
        json_insert(&self.pool, "graphql_stubs", stub.id, stub).await
    }
    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        json_delete(&self.pool, "graphql_stubs", id).await
    }
    async fn clear(&self) -> StorageResult<()> {
        json_clear(&self.pool, "graphql_stubs").await
    }
}

// === GrpcStubStore ===

pub struct SqliteGrpcStubStore {
    pool: SqlitePool,
}

impl SqliteGrpcStubStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl GrpcStubStore for SqliteGrpcStubStore {
    async fn get(&self, id: &Uuid) -> StorageResult<Option<GrpcStub>> {
        json_get(&self.pool, "grpc_stubs", id).await
    }
    async fn get_all(&self) -> StorageResult<Vec<GrpcStub>> {
        json_get_all(&self.pool, "grpc_stubs").await
    }
    async fn insert(&self, stub: &GrpcStub) -> StorageResult<()> {
        json_insert_with_cols(
            &self.pool,
            "grpc_stubs",
            &["service", "method"],
            vec![stub.service.clone(), stub.method.clone()],
            stub.id,
            stub,
        )
        .await
    }
    async fn delete(&self, id: &Uuid) -> StorageResult<bool> {
        json_delete(&self.pool, "grpc_stubs", id).await
    }
    async fn find_by_service_method(
        &self,
        service: &str,
        method: &str,
    ) -> StorageResult<Vec<GrpcStub>> {
        // Exact (service, method) — indexed equality lookup.
        json_query(
            &self.pool,
            "SELECT data FROM grpc_stubs WHERE service = ?1 AND method = ?2".to_string(),
            vec![service.to_string(), method.to_string()],
        )
        .await
    }
    async fn clear(&self) -> StorageResult<()> {
        json_clear(&self.pool, "grpc_stubs").await
    }
}

use rusqlite::OptionalExtension;

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use mockpilot_core::contract::Contract;
    use mockpilot_core::journal::{RecordedRequest, ServeEvent};
    use mockpilot_core::matching::{HttpMethod, RequestPattern, UrlPattern};
    use mockpilot_core::scenario::Scenario;
    use mockpilot_core::stub::{ResponseDefinition, StubMapping};
    use std::collections::HashMap;
    use uuid::Uuid;

    fn temp_db() -> String {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("mockpilot_test_{}.db", Uuid::new_v4()));
        path.to_string_lossy().to_string()
    }

    fn make_request_pattern(path: &str) -> RequestPattern {
        RequestPattern {
            method: Some(HttpMethod::Get),
            url: UrlPattern::UrlPath(path.to_string()),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        }
    }

    fn make_stub(path: &str) -> StubMapping {
        StubMapping::new(make_request_pattern(path), ResponseDefinition::default())
    }

    fn make_serve_event(url: &str) -> ServeEvent {
        ServeEvent {
            id: Uuid::new_v4(),
            stub_id: None,
            request: RecordedRequest {
                method: "GET".to_string(),
                url: url.to_string(),
                headers: HashMap::new(),
                query_params: HashMap::new(),
                body: None,
            },
            response: None,
            was_matched: false,
            match_result: None,
            timestamp: Utc::now(),
            duration_ms: None,
        }
    }

    fn make_contract(name: &str) -> Contract {
        Contract {
            id: Uuid::new_v4(),
            name: name.to_string(),
            interactions: vec![],
            source_url: None,
            created_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn test_create_sqlite_storage() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path);
        assert!(storage.is_ok());
    }

    #[tokio::test]
    async fn test_stub_insert_and_get() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();
        let stub = make_stub("/api/test");

        storage.stubs.insert(&stub).await.unwrap();
        let fetched = storage.stubs.get(&stub.id).await.unwrap();

        assert!(fetched.is_some());
        let fetched = fetched.unwrap();
        assert_eq!(fetched.id, stub.id);
        assert_eq!(fetched.priority, stub.priority);
        assert_eq!(fetched.response.status, 200);
    }

    #[tokio::test]
    async fn test_stub_get_all_ordered() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();

        let mut stub1 = make_stub("/api/first");
        stub1.priority = 10;
        let mut stub2 = make_stub("/api/second");
        stub2.priority = 1;

        storage.stubs.insert(&stub1).await.unwrap();
        storage.stubs.insert(&stub2).await.unwrap();

        let all = storage.stubs.get_all().await.unwrap();
        assert_eq!(all.len(), 2);
        // Lower priority number comes first (ORDER BY priority, insertion_index)
        assert_eq!(all[0].id, stub2.id);
        assert_eq!(all[1].id, stub1.id);
    }

    #[tokio::test]
    async fn test_stub_update() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();
        let mut stub = make_stub("/api/update-me");
        stub.priority = 5;

        storage.stubs.insert(&stub).await.unwrap();

        stub.priority = 1;
        storage.stubs.update(&stub).await.unwrap();

        let fetched = storage.stubs.get(&stub.id).await.unwrap().unwrap();
        assert_eq!(fetched.priority, 1);
    }

    #[tokio::test]
    async fn test_stub_delete() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();
        let stub = make_stub("/api/delete-me");

        storage.stubs.insert(&stub).await.unwrap();
        let deleted = storage.stubs.delete(&stub.id).await.unwrap();
        assert!(deleted);

        let fetched = storage.stubs.get(&stub.id).await.unwrap();
        assert!(fetched.is_none());
    }

    #[tokio::test]
    async fn test_stub_clear_and_count() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();

        for i in 0..3 {
            let stub = make_stub(&format!("/api/item/{}", i));
            storage.stubs.insert(&stub).await.unwrap();
        }

        assert_eq!(storage.stubs.count().await.unwrap(), 3);

        storage.stubs.clear().await.unwrap();
        assert_eq!(storage.stubs.count().await.unwrap(), 0);
    }

    #[tokio::test]
    async fn test_stub_batch_insert_and_delete() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();

        let stubs: Vec<StubMapping> = (0..3)
            .map(|i| make_stub(&format!("/api/batch/{}", i)))
            .collect();

        storage.stubs.insert_batch(&stubs).await.unwrap();
        assert_eq!(storage.stubs.count().await.unwrap(), 3);

        let ids_to_delete = vec![stubs[0].id, stubs[1].id];
        let deleted = storage.stubs.delete_batch(&ids_to_delete).await.unwrap();
        assert_eq!(deleted, 2);
        assert_eq!(storage.stubs.count().await.unwrap(), 1);

        // Remaining stub should be the third one
        let remaining = storage.stubs.get(&stubs[2].id).await.unwrap();
        assert!(remaining.is_some());
    }

    #[tokio::test]
    async fn test_journal_add_and_get() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();
        let event = make_serve_event("/test");

        storage.journal.add(&event).await.unwrap();
        let fetched = storage.journal.get(&event.id).await.unwrap();

        assert!(fetched.is_some());
        let fetched = fetched.unwrap();
        assert_eq!(fetched.id, event.id);
        assert_eq!(fetched.request.url, "/test");
        assert_eq!(fetched.request.method, "GET");
    }

    #[tokio::test]
    async fn test_journal_get_recent() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();

        for i in 0..3 {
            let event = make_serve_event(&format!("/test/{}", i));
            storage.journal.add(&event).await.unwrap();
        }

        let recent = storage.journal.get_recent(2, 0).await.unwrap();
        assert_eq!(recent.len(), 2);
    }

    #[tokio::test]
    async fn test_journal_count_and_clear() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();

        for i in 0..3 {
            let event = make_serve_event(&format!("/test/{}", i));
            storage.journal.add(&event).await.unwrap();
        }

        assert_eq!(storage.journal.count().await.unwrap(), 3);

        storage.journal.clear().await.unwrap();
        assert_eq!(storage.journal.count().await.unwrap(), 0);
    }

    #[tokio::test]
    async fn test_journal_find_by_url() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();

        storage
            .journal
            .add(&make_serve_event("/api/users"))
            .await
            .unwrap();
        storage
            .journal
            .add(&make_serve_event("/api/users/123"))
            .await
            .unwrap();
        storage
            .journal
            .add(&make_serve_event("/api/orders"))
            .await
            .unwrap();

        let found = storage.journal.find_by_url("/api/users").await.unwrap();
        assert_eq!(found.len(), 2);

        let found = storage.journal.find_by_url("/api/orders").await.unwrap();
        assert_eq!(found.len(), 1);
    }

    #[tokio::test]
    async fn test_scenario_create_get_transition() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();

        let scenario = Scenario::new("test-scenario");
        storage.scenarios.create_or_update(&scenario).await.unwrap();

        let fetched = storage.scenarios.get("test-scenario").await.unwrap();
        assert!(fetched.is_some());
        let fetched = fetched.unwrap();
        assert_eq!(fetched.name, "test-scenario");
        assert_eq!(fetched.current_state, "Started");

        storage
            .scenarios
            .set_state("test-scenario", "Step2")
            .await
            .unwrap();

        let updated = storage
            .scenarios
            .get("test-scenario")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.current_state, "Step2");
    }

    #[tokio::test]
    async fn test_scenario_reset() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();

        let scenario = Scenario::new("reset-scenario");
        storage.scenarios.create_or_update(&scenario).await.unwrap();

        storage
            .scenarios
            .set_state("reset-scenario", "Advanced")
            .await
            .unwrap();
        let s = storage
            .scenarios
            .get("reset-scenario")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(s.current_state, "Advanced");

        storage.scenarios.reset("reset-scenario").await.unwrap();
        let s = storage
            .scenarios
            .get("reset-scenario")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(s.current_state, "Started");
    }

    #[tokio::test]
    async fn test_contract_crud() {
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();

        let contract = make_contract("test-contract");
        storage.contracts.insert(&contract).await.unwrap();

        let fetched = storage.contracts.get(&contract.id).await.unwrap();
        assert!(fetched.is_some());
        let fetched = fetched.unwrap();
        assert_eq!(fetched.name, "test-contract");
        assert_eq!(fetched.id, contract.id);

        let all = storage.contracts.get_all().await.unwrap();
        assert_eq!(all.len(), 1);

        let deleted = storage.contracts.delete(&contract.id).await.unwrap();
        assert!(deleted);

        let fetched = storage.contracts.get(&contract.id).await.unwrap();
        assert!(fetched.is_none());
    }

    #[tokio::test]
    async fn test_sse_stub_persists_across_reopen() {
        use mockpilot_core::stub::sse::SseStub;
        let db_path = temp_db();
        let id;
        {
            let storage = create_sqlite_storage(&db_path).unwrap();
            let stub = SseStub::new("/events".to_string());
            id = stub.id;
            storage.sse_stubs.insert(&stub).await.unwrap();
        }
        // Reopen from the same file — the stub must survive (it used to be lost
        // because SQLite fell back to in-memory for SSE stubs).
        let storage = create_sqlite_storage(&db_path).unwrap();
        assert!(storage.sse_stubs.get(&id).await.unwrap().is_some());
        assert_eq!(storage.sse_stubs.get_all().await.unwrap().len(), 1);
        assert_eq!(
            storage
                .sse_stubs
                .find_by_url("/events")
                .await
                .unwrap()
                .len(),
            1
        );

        let deleted = storage.sse_stubs.delete(&id).await.unwrap();
        assert!(deleted);
        assert!(storage.sse_stubs.get_all().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_websocket_stub_find_by_url_indexed() {
        use mockpilot_core::stub::websocket::WebSocketStub;
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();
        let stub = WebSocketStub::new("/ws/chat".to_string());
        storage.websocket_stubs.insert(&stub).await.unwrap();

        // Exact match and parent-prefix match both resolve via the indexed query.
        assert_eq!(
            storage
                .websocket_stubs
                .find_by_url("/ws/chat")
                .await
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            storage
                .websocket_stubs
                .find_by_url("/ws/chat/room1")
                .await
                .unwrap()
                .len(),
            1
        );
        // Non-matching path returns nothing.
        assert!(storage
            .websocket_stubs
            .find_by_url("/ws/other")
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn test_grpc_stub_persists_and_finds() {
        use mockpilot_core::stub::grpc::GrpcStub;
        let db_path = temp_db();
        let storage = create_sqlite_storage(&db_path).unwrap();
        let stub = GrpcStub::new(
            "pkg.Svc".to_string(),
            "DoThing".to_string(),
            serde_json::json!({"ok": true}),
        );
        storage.grpc_stubs.insert(&stub).await.unwrap();

        let found = storage
            .grpc_stubs
            .find_by_service_method("pkg.Svc", "DoThing")
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert!(storage
            .grpc_stubs
            .find_by_service_method("pkg.Svc", "Other")
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn test_wal_mode_enabled() {
        let db_path = temp_db();
        let _storage = create_sqlite_storage(&db_path).unwrap();

        // Verify WAL mode by opening a connection to the same DB
        let manager = SqliteConnectionManager::file(&db_path);
        let pool = Pool::builder().max_size(1).build(manager).unwrap();
        let conn = pool.get().unwrap();

        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode;", [], |row| row.get(0))
            .unwrap();
        assert_eq!(journal_mode.to_lowercase(), "wal");
    }
}
