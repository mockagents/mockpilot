# MockPilot — Consolidated Code Review

**Date:** 2026-06-17
**Reviewer:** Automated static analysis (no Rust toolchain available; `cargo clippy` / `cargo test` not run)
**Scope:** Full workspace — all Rust crates + React/TypeScript UI
**Run type:** Second run (prior report on this branch superseded by full fresh-pass analysis)

---

## Summary Table

| Severity | Count |
|----------|-------|
| Critical | 2     |
| High     | 8     |
| Medium   | 11    |
| Low      | 9     |
| **Total**| **30**|

---

## Critical

---

### MP-001 — No Authentication on Admin API

| Field | Value |
|-------|-------|
| **Severity** | Critical |
| **Category** | Security |
| **Location** | `crates/mockpilot-admin/src/routes.rs` — `admin_router()` |
| **Status** | Open |

**Description:**
The admin API (port 8081 by default) has zero authentication. Any network-reachable client can create/update/delete stubs, wipe all data via `POST /__admin/reset`, start/stop recording proxies, manage scenarios, and read the entire request journal. In a cloud or shared environment this is a complete security boundary failure.

**Suggested Fix:**
Add a configurable API-key or bearer-token auth middleware to the admin router. A `tower::layer` before the routes is the cleanest axum pattern:

```rust
// In admin_router() — wrap the router with an auth layer
Router::new()
    .merge(stub_routes())
    // ...
    .layer(AuthLayer::new(config.admin_secret.clone()))
```

Alternatively, restrict the listen address to `127.0.0.1` in the default config and document that any non-loopback bind requires the operator to add their own auth proxy.

**Acceptance Criteria:**
- Requests without the correct credential return `401 Unauthorized`.
- A dedicated integration test verifies unauthenticated calls are rejected.
- Default config binds admin to `127.0.0.1` only.

---

### MP-002 — Permissive CORS Allows Cross-Origin Admin Access

| Field | Value |
|-------|-------|
| **Severity** | Critical |
| **Category** | Security |
| **Location** | `crates/mockpilot-admin/src/routes.rs` — `CorsLayer::permissive()` |
| **Status** | Open |

**Description:**
`CorsLayer::permissive()` reflects any `Origin` header and allows all methods and headers, including credentials. Combined with the lack of authentication (MP-001), any web page the operator visits while the admin is accessible can silently manipulate all stubs. Even after MP-001 is fixed, CSRF attacks remain unless CORS is tightened.

**Suggested Fix:**
Replace with an explicit allowlist:

```rust
CorsLayer::new()
    .allow_origin(config.admin_cors_origins.iter().map(|o| o.parse().unwrap()))
    .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
    .allow_headers([CONTENT_TYPE, AUTHORIZATION])
```

Default the allowlist to `http://localhost:3000` (the dev UI) only.

**Acceptance Criteria:**
- A cross-origin request from an unlisted origin is rejected with `403` / missing CORS headers.
- The allowed origins are configurable via `MockPilotConfig`.

---

## High

---

### MP-003 — PostgreSQL Backend Loses Protocol-Specific Stubs on Restart

| Field | Value |
|-------|-------|
| **Severity** | High |
| **Category** | Correctness / Data integrity |
| **Location** | `crates/mockpilot-storage/src/postgres.rs:31–34` |
| **Status** | Open |

**Description:**
`create_postgres_storage` assigns `InMemoryStubStore` for SSE, WebSocket, GraphQL, and gRPC stub stores. These stubs are never persisted to the database; they vanish on every server restart. Operators using PostgreSQL for durability will silently lose these stubs.

**Suggested Fix:**
Implement PostgreSQL-backed stores for all four protocol types, or store them in a shared `stubs` table with a `protocol` discriminator column and share the existing `PostgresStubStore` implementation.

**Acceptance Criteria:**
- WebSocket/SSE/GraphQL/gRPC stubs survive a server restart when PostgreSQL backend is configured.
- An integration test creates stubs of each type, restarts storage, and reads them back.

---

### MP-004 — `json_equal` with `ignore_array_order` Has Bipartite-Matching Bug

| Field | Value |
|-------|-------|
| **Severity** | High |
| **Category** | Correctness / Pattern matching |
| **Location** | `crates/mockpilot-core/src/matching/pattern.rs` — `json_equal()`, lines ~343–363 |
| **Status** | Open |

**Description:**
The order-insensitive array comparison uses two independent loops without coordination:
- Loop 1 (verify each actual element has *some* expected match) reads `!matched[i]` but `matched` is never modified in this loop, so `!matched[i]` is always `true`. Loop 1 therefore only checks existence, not exclusivity.
- Loop 2 greedily marks expected elements as consumed.

Because Loop 1 runs first and Loop 2 runs second without sharing state, duplicate actual values can all "consume" the same expected slot. Concrete failure: `actual = [1, 1]`, `expected = [1, 1]` → Loop 2 marks `matched[0]` twice, leaving `matched[1] = false` → returns `false` even though the arrays are equal under bag semantics.

**Suggested Fix:**
Replace with a single-pass bipartite matching approach:

```rust
fn json_array_bag_equal(actual: &[Value], expected: &[Value]) -> bool {
    if actual.len() != expected.len() { return false; }
    let mut used = vec![false; expected.len()];
    for a in actual {
        let found = expected.iter().enumerate()
            .find(|(i, e)| !used[*i] && json_equal(a, e, true))
            .map(|(i, _)| i);
        match found {
            Some(i) => used[i] = true,
            None => return false,
        }
    }
    true
}
```

**Acceptance Criteria:**
- `json_equal([1,1], [1,1], ignore_order=true)` returns `true`.
- `json_equal([1,1], [1,2], ignore_order=true)` returns `false`.
- `json_equal([1,2,3], [3,2,1], ignore_order=true)` returns `true`.
- All existing tests continue to pass.

---

### MP-005 — Unknown HTTP Methods Silently Mapped to `Any`

| Field | Value |
|-------|-------|
| **Severity** | High |
| **Category** | Correctness / Routing |
| **Location** | `crates/mockpilot-core/src/matching/request_matcher.rs` — `HttpMethod::from_str()` |
| **Status** | Open |

**Description:**
`HttpMethod::from_str` maps every unrecognized string (e.g. `CONNECT`, `PATCH`, custom extension methods) to `HttpMethod::Any`. A stub registered for `PATCH /resource` will silently match every method including `DELETE`, `PUT`, and `CONNECT` if those method strings happen to be unrecognized. This can cause unexpected matches and can obscure bugs in client stubs.

**Suggested Fix:**
Return `HttpMethod::Custom(method_string)` for unrecognized verbs and compare strings directly during matching, or return an error and reject stubs with unknown methods at creation time.

```rust
impl FromStr for HttpMethod {
    type Err = Infallible;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.to_uppercase().as_str() {
            "GET"     => HttpMethod::Get,
            "POST"    => HttpMethod::Post,
            // ...
            other     => HttpMethod::Custom(other.to_owned()),
        })
    }
}
```

**Acceptance Criteria:**
- A stub with method `PATCH` does not match a `DELETE` request.
- `CONNECT` requests are not matched by any standard-method stub.
- Existing tests pass; a new test covers the custom-method case.

---

### MP-006 — N+1 Storage Queries in HTTP Mock Handler

| Field | Value |
|-------|-------|
| **Severity** | High |
| **Category** | Performance |
| **Location** | `crates/mockpilot-protocol/src/http/handler.rs` — `handle_request()` |
| **Status** | Open |

**Description:**
`StubRouter::find_candidates` returns a `Vec<StubId>`. The handler then fetches each candidate individually from storage in a sequential loop (`storage.stubs.get(&stub_id).await`). For a request that generates N candidates (e.g., many stubs at the same path), this is N round-trips to the storage layer. With SQLite this is N synchronous database calls via `spawn_blocking`; with PostgreSQL it is N network round-trips.

**Suggested Fix:**
Add a `get_batch(ids: &[StubId]) -> Result<Vec<StubMapping>>` method to `StubStore` and use a single `IN (...)` query:

```sql
SELECT * FROM stubs WHERE id IN (?, ?, ?)
```

The handler then calls `get_batch(&candidates)` once.

**Acceptance Criteria:**
- `StubStore` trait has a `get_batch` method.
- All storage backends implement it.
- HTTP handler uses `get_batch` instead of a loop of `get` calls.
- A benchmark or integration test demonstrates single-query behavior.

---

### MP-007 — Regex Compiled on Every Request for `UrlPattern::UrlRegex` / `UrlPathRegex`

| Field | Value |
|-------|-------|
| **Severity** | High |
| **Category** | Performance |
| **Location** | `crates/mockpilot-core/src/matching/request_matcher.rs` — `UrlPattern::matches()` |
| **Status** | Open |

**Description:**
`UrlPattern::UrlRegex(pattern)` and `UrlPattern::UrlPathRegex(pattern)` call `Regex::new(pattern)` inside their `matches()` implementations on every incoming request. Regex compilation is expensive (typically microseconds to milliseconds). Under load this becomes a bottleneck and a potential DoS vector (a stub with a catastrophically backtracking regex compiled repeatedly).

`StringPattern::Matches` correctly uses a process-wide `OnceLock<Mutex<HashMap<String, Arc<Regex>>>>` cache; the same pattern should be applied here.

**Suggested Fix:**
Route `UrlPattern` regex compilation through the same `cached_regex()` helper used by `StringPattern`.

**Acceptance Criteria:**
- `UrlPattern::UrlRegex` and `UrlPathRegex` look up a pre-compiled `Regex` from the shared cache.
- No per-request allocation spike for regex-pattern stubs under repeated requests.

---

### MP-008 — PostgresScenarioStore::set_state Is Non-Atomic (TOCTOU Race)

| Field | Value |
|-------|-------|
| **Severity** | High |
| **Category** | Concurrency |
| **Location** | `crates/mockpilot-storage/src/postgres.rs` — `PostgresScenarioStore::set_state()`, lines ~497–512 |
| **Status** | Open |

**Description:**
`set_state` issues a `SELECT` to fetch the current scenario, validates the required_state, then issues an `UPDATE`. These are two separate SQL statements with no transaction. Under concurrent load, two requests can both pass the required_state check and both advance the state, causing a scenario to skip states or transition incorrectly.

**Suggested Fix:**
Wrap the read–validate–write in a serializable transaction:

```sql
BEGIN;
SELECT state FROM scenarios WHERE name = $1 FOR UPDATE;
-- validate required_state in application code
UPDATE scenarios SET state = $2 WHERE name = $1;
COMMIT;
```

Or use a conditional `UPDATE ... WHERE state = $required AND name = $name` and check `rows_affected == 1`.

**Acceptance Criteria:**
- Scenario state transitions are serializable under concurrent requests.
- A test fires two concurrent transitions and verifies only one succeeds.

---

### MP-009 — `POST /__admin/reset` Wipes All Data Without Auth or Confirmation

| Field | Value |
|-------|-------|
| **Severity** | High |
| **Category** | Security / Correctness |
| **Location** | `crates/mockpilot-admin/src/handlers/system.rs` — `reset_all()` |
| **Status** | Open |

**Description:**
`POST /__admin/reset` calls `storage.stubs.clear()`, `storage.journal.clear()`, `storage.scenarios.clear()`, and `storage.contracts.clear()` without any authentication, confirmation token, or rate limiting. A single unauthenticated HTTP call destroys all data. Even after MP-001 is fixed, this endpoint deserves extra protection (e.g., a required `?confirm=true` query parameter or a dedicated admin role).

**Suggested Fix:**
- After MP-001 is implemented, gate this endpoint behind the admin credential.
- Require an explicit body or query param: `{"confirm": true}`.
- Log the caller IP and a warning-level audit event before executing.

**Acceptance Criteria:**
- Request without `confirm=true` body returns `400 Bad Request`.
- Request without auth (after MP-001) returns `401`.
- An audit log line is emitted.

---

### MP-010 — Accepted Fields Silently Ignored at Serve Time

| Field | Value |
|-------|-------|
| **Severity** | High |
| **Category** | API / Correctness |
| **Location** | `crates/mockpilot-core/src/stub/stub_mapping.rs`; `crates/mockpilot-protocol/src/http/handler.rs` |
| **Status** | Open |

**Description:**
The following fields are accepted in stub JSON, stored, and returned in GET responses, but are never acted upon when serving:

| Field | Type | Expected behavior | Actual behavior |
|-------|------|-------------------|-----------------|
| `response.body.type = "Base64"` | `ResponseBody::Base64` | Decode base64 and send binary | Falls through `_ => String::new()` |
| `response.fault` | `FaultType` | Inject fault (empty/malformed/reset/random) | Never read |
| `response.proxyBaseUrl` | `String` | Proxy to a different host per-stub | Never read |
| `response.statusMessage` | `String` | Set HTTP reason phrase | Never read |

Operators who configure these fields will silently receive an empty-body `200 OK` instead of an error or the intended behavior.

**Suggested Fix:**
Either implement the fields or reject them at stub creation time using the existing `first_unsupported()` / `first_unsupported_pattern()` pattern. At minimum, `ResponseBody::Base64` (decode with `base64::decode`) and `FaultType` (return empty/malformed/reset responses) should be implemented as they are the most commonly used WireMock-compatible features.

**Acceptance Criteria:**
- `ResponseBody::Base64` delivers the decoded binary body with the correct `Content-Type`.
- `FaultType::EmptyResponse` closes the connection without sending a body.
- `FaultType::ConnectionReset` resets the TCP connection.
- `response.proxyBaseUrl` is either implemented or rejected with `422 Unprocessable Entity` at creation.
- `response.statusMessage` is either set in the response or documented as no-op.

---

## Medium

---

### MP-011 — Poisoned RwLock Panics in Memory Storage

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Correctness / Resilience |
| **Location** | `crates/mockpilot-storage/src/memory.rs` — lines ~113, ~225, ~256 |
| **Status** | Open |

**Description:**
`InMemoryJournalStore::get`, `InMemoryScenarioStore::create_or_update`, and `InMemoryContractStore::insert` call `.unwrap()` on `RwLock::read()` / `RwLock::write()`. If any task panics while holding the lock, all subsequent requests to these stores will also panic, taking down the server.

**Suggested Fix:**
Use `.unwrap_or_else(|e| e.into_inner())` for poison recovery:

```rust
let guard = self.entries.read().unwrap_or_else(|e| e.into_inner());
```

**Acceptance Criteria:**
- All `.unwrap()` calls on lock acquisitions in `memory.rs` are replaced with poison-tolerant alternatives.
- `cargo clippy` reports no `unwrap_used` lints in this file.

---

### MP-012 — `scenario.set_state` Silently No-Ops for Non-Existent Scenarios

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Correctness |
| **Location** | `crates/mockpilot-storage/src/memory.rs` — `InMemoryScenarioStore::set_state()` and `reset()` |
| **Status** | Open |

**Description:**
`set_state` and `reset` for non-existent scenario names return `Ok(())` without modifying any state. Callers (including the HTTP handler) receive no signal that the scenario doesn't exist, making it impossible to distinguish "transition succeeded" from "scenario not found."

**Suggested Fix:**
Return `Err(StorageError::NotFound)` when the scenario name is absent:

```rust
let mut map = self.scenarios.write()...;
let scenario = map.get_mut(&name).ok_or(StorageError::NotFound)?;
```

**Acceptance Criteria:**
- `set_state` for a non-existent scenario returns `Err(StorageError::NotFound)`.
- The HTTP handler propagates a `404 Not Found` to the client.
- Existing scenario tests pass.

---

### MP-013 — TOCTOU Race in `update_stub` and `delete_stub`

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Concurrency |
| **Location** | `crates/mockpilot-admin/src/handlers/stubs.rs` — `update_stub()`, `delete_stub()` |
| **Status** | Open |

**Description:**
Both handlers read the existing stub (`storage.stubs.get(&id)`) to verify it exists, then perform a separate write (`storage.stubs.update()` / `storage.stubs.delete()`). Between the read and the write, another request could delete or replace the stub, leading to silent overwrites of newer data or `NotFound` errors on the write that are surfaced as 500s.

**Suggested Fix:**
For SQLite/PostgreSQL, use `UPDATE ... WHERE id = ?` and check `rows_affected == 1`; return `404` if zero. Expose a `compare_and_swap` or `update_if_exists` method on `StubStore`. For memory storage, hold the write lock across both operations.

**Acceptance Criteria:**
- Concurrent `DELETE` and `GET` on the same stub ID do not cause a 500 error.
- `update_stub` returns `404` if the stub was deleted between the read and write.

---

### MP-014 — `GET /stubs` Returns All Stubs Without Pagination

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Performance / API design |
| **Location** | `crates/mockpilot-admin/src/handlers/stubs.rs` — `list_stubs()` |
| **Status** | Open |

**Description:**
`list_stubs` calls `storage.stubs.get_all()` and returns every stub in a single JSON response. With thousands of stubs this can produce multi-megabyte responses, increase memory pressure, and stall the admin UI.

**Suggested Fix:**
Add `?limit=N&offset=M` query parameters to `GET /stubs`. Return a `{ "stubs": [...], "total": N, "offset": M, "limit": N }` envelope.

**Acceptance Criteria:**
- `GET /stubs?limit=50&offset=0` returns at most 50 stubs.
- Response includes `total` count.
- Default limit is documented and set to a reasonable value (e.g., 200).

---

### MP-015 — `insertion_index` Always 0 — No Stable Tie-Breaking

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Correctness / API design |
| **Location** | `crates/mockpilot-admin/src/handlers/stubs.rs` — `create_stub()` |
| **Status** | Open |

**Description:**
`insertion_index` is designed to give stubs a stable secondary sort key when priorities are equal, but it is always set to `0` at creation time. All same-priority stubs have the same `insertion_index`, so matching order among them is arbitrary (HashMap iteration order).

**Suggested Fix:**
Use an atomic counter to assign a monotonically increasing `insertion_index` on creation:

```rust
static NEXT_INDEX: AtomicU64 = AtomicU64::new(1);
stub.insertion_index = NEXT_INDEX.fetch_add(1, Ordering::Relaxed);
```

**Acceptance Criteria:**
- Every newly created stub has a unique, increasing `insertion_index`.
- `StubRouter` uses `(priority, insertion_index)` as the sort key.
- First-in-first-matched semantics are deterministic for same-priority stubs.

---

### MP-016 — Levenshtein Distance Operates on Raw Bytes, Not Unicode Code Points

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Correctness |
| **Location** | `crates/mockpilot-core/src/matching/pattern.rs` — `normalized_levenshtein()` |
| **Status** | Open |

**Description:**
`normalized_levenshtein` indexes into `&str` as `&[u8]` bytes. Multi-byte UTF-8 characters (e.g., emoji, accented characters) are counted as multiple edit "characters." A string like `"café"` is 5 bytes but 4 code points; the distance calculation will be inflated for non-ASCII bodies or URLs. Near-miss reporting will be inaccurate.

**Suggested Fix:**
Operate on `char` iterators:

```rust
let a: Vec<char> = a.chars().collect();
let b: Vec<char> = b.chars().collect();
// ... use a.len(), b.len(), a[i], b[j]
```

**Acceptance Criteria:**
- `normalized_levenshtein("café", "cafe")` reports distance 1 (one substitution), not 2.
- Existing tests pass.

---

### MP-017 — JSON Body Serialization Failure Silently Produces Empty Response Body

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Correctness / Error handling |
| **Location** | `crates/mockpilot-protocol/src/http/handler.rs` — `build_response_body()` |
| **Status** | Open |

**Description:**
`serde_json::to_string(v).unwrap_or_default()` silently returns an empty string if serialization fails, producing a `200 OK` with no body and no log line. While `serde_json::Value` is unlikely to fail serialization in practice, the silent failure mode is dangerous if this arm is ever extended.

**Suggested Fix:**
Log a warning and return an internal error:

```rust
serde_json::to_string(v).map_err(|e| {
    tracing::error!("Failed to serialize JSON body: {}", e);
    StatusCode::INTERNAL_SERVER_ERROR
})?
```

**Acceptance Criteria:**
- A serialization failure returns `500` rather than `200` with an empty body.
- An error-level log line is emitted with the stub ID.

---

### MP-018 — Proxy Response Binary Bodies Silently Dropped

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Correctness |
| **Location** | `crates/mockpilot-protocol/src/http/handler.rs` — `proxy_to_target()` |
| **Status** | Open |

**Description:**
`response.text().await.unwrap_or_default()` reads the proxied response as UTF-8 text. Binary responses (images, PDFs, compressed files, protobuf) are silently truncated or corrupted. `unwrap_or_default()` further swallows decode errors.

**Suggested Fix:**
Use `response.bytes().await` and stream the raw bytes directly to the client:

```rust
let body_bytes = response.bytes().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
```

**Acceptance Criteria:**
- A proxied `image/png` response arrives at the client byte-for-byte identical to what the upstream returned.
- Binary content-types are forwarded correctly.

---

### MP-019 — SQLite `get_all` Silently Discards Deserialization Errors

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Correctness / Error handling |
| **Location** | `crates/mockpilot-storage/src/sqlite.rs` — `SqliteStubStore::get_all()` |
| **Status** | Open |

**Description:**
`rows.filter_map(|r| r.ok())` silently drops any rows that fail to deserialize. A corrupt or schema-migrated row causes that stub to disappear from all routing decisions without any log line or error. Operators have no way to know stubs were silently dropped on startup.

**Suggested Fix:**
Log a warning for each failed row:

```rust
for row in rows {
    match row {
        Ok(stub) => stubs.push(stub),
        Err(e) => tracing::warn!("Skipping corrupt stub row: {}", e),
    }
}
```

**Acceptance Criteria:**
- A `WARN`-level log line is emitted for each skipped row, including the row ID.
- The server does not silently lose stubs without operator visibility.

---

### MP-020 — `Uuid::parse_str().unwrap_or_default()` Silently Returns Nil UUID

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Correctness / Error handling |
| **Location** | `crates/mockpilot-storage/src/sqlite.rs` — multiple row-mapping closures |
| **Status** | Open |

**Description:**
When a stub's UUID string in the database is malformed, `Uuid::parse_str(&id_str).unwrap_or_default()` returns `Uuid::nil()` (all zeros). All such stubs get the same nil UUID, causing ID collisions and incorrect routing behavior.

**Suggested Fix:**
Return a `StorageError` on parse failure and propagate it through `filter_map` or log and skip:

```rust
let id = Uuid::parse_str(&id_str).map_err(|e| rusqlite::Error::InvalidColumnType(...))?;
```

**Acceptance Criteria:**
- A malformed UUID in the database causes a `WARN` log and skips the row, not a nil-UUID collision.
- No two stubs in the active router share the nil UUID.

---

### MP-021 — No Versioned Database Migrations

| Field | Value |
|-------|-------|
| **Severity** | Medium |
| **Category** | Maintainability / Ops |
| **Location** | `crates/mockpilot-storage/src/sqlite.rs` — `run_migrations()` |
| **Status** | Open |

**Description:**
`run_migrations` executes a single block of `CREATE TABLE IF NOT EXISTS` statements. There is no schema version table, no migration history, and no way to evolve the schema without manually modifying all existing databases. Adding a column currently requires `ALTER TABLE` to be added inline with no guarantee it runs only once or in the correct order.

**Suggested Fix:**
Use `rusqlite_migration` or `refinery` crate, or implement a simple version table:

```sql
CREATE TABLE IF NOT EXISTS schema_version (version INTEGER PRIMARY KEY);
```

Then gate each migration on `SELECT MAX(version) FROM schema_version`.

**Acceptance Criteria:**
- The schema has a version number tracked in the database.
- A new migration (e.g., adding a column) can be added without breaking existing databases.
- Migrations run on startup and are idempotent.

---

## Low

---

### MP-022 — `cached_regex` Uses Two Lock Acquisitions (Inefficient but Benign TOCTOU)

| Field | Value |
|-------|-------|
| **Severity** | Low |
| **Category** | Performance / Concurrency |
| **Location** | `crates/mockpilot-core/src/matching/pattern.rs` — `cached_regex()` |
| **Status** | Open |

**Description:**
`cached_regex` checks the cache under one lock acquisition, drops the lock, compiles the regex, then acquires the lock again to insert. In the window between the two lock acquisitions, two threads may both compile the same regex. The result is benign (the cache just gets the same value set twice), but it wastes CPU on duplicate compilations and introduces an unnecessary locking round-trip per cache miss.

**Suggested Fix:**
Use `HashMap::entry().or_insert_with(...)` inside a single lock scope:

```rust
let mut cache = regex_cache().lock().unwrap_or_else(|e| e.into_inner());
cache.entry(pattern.to_string()).or_insert_with(|| Arc::new(Regex::new(pattern).unwrap()))
```

**Acceptance Criteria:**
- The regex cache is populated under a single lock acquisition.
- No duplicate compilations occur under concurrent requests to the same pattern.

---

### MP-023 — `StubRouter::dynamic_stubs` Sorted on Every Insert (O(n log n) per Add)

| Field | Value |
|-------|-------|
| **Severity** | Low |
| **Category** | Performance |
| **Location** | `crates/mockpilot-core/src/matching/trie.rs` — `StubRouter::insert()` or `rebuild()` |
| **Status** | Open |

**Description:**
`dynamic_stubs` is sorted by priority after each insertion. For N stubs added during initialization (`rebuild()`), this results in O(N² log N) total work. For large stub sets (thousands of stubs), startup is noticeably slow.

**Suggested Fix:**
Sort `dynamic_stubs` once after `rebuild()` completes, not after each individual insert:

```rust
fn rebuild(&mut self, stubs: &[StubMapping]) {
    // ... insert all ...
    self.dynamic_stubs.sort_by_key(|s| s.priority);
}
```

**Acceptance Criteria:**
- `StubRouter::rebuild()` with 10,000 stubs completes in under 1 second.
- Sort is called once per rebuild, not per insertion.

---

### MP-024 — Journal and Event Write Failures Silently Swallowed

| Field | Value |
|-------|-------|
| **Severity** | Low |
| **Category** | Correctness / Observability |
| **Location** | `crates/mockpilot-protocol/src/http/handler.rs` — multiple `let _ = ...` call sites |
| **Status** | Open |

**Description:**
`let _ = state.storage.journal.add(...).await` and broadcast `event_tx.send(...)` errors are silently discarded. While it is correct not to fail the mock response due to a journal write error, the operator has no visibility into journal write failures or dropped WebSocket events.

**Suggested Fix:**
Log at `WARN` level when a journal write or event broadcast fails:

```rust
if let Err(e) = state.storage.journal.add(&entry).await {
    tracing::warn!("Failed to write journal entry: {}", e);
}
```

**Acceptance Criteria:**
- Journal write failures produce a `WARN` log line with the error.
- Broadcast errors (e.g., no receivers) produce a `DEBUG` log line.

---

### MP-025 — `apply_delay` Silently Returns 0ms for LogNormal and ChunkedDribble

| Field | Value |
|-------|-------|
| **Severity** | Low |
| **Category** | Correctness |
| **Location** | `crates/mockpilot-protocol/src/http/handler.rs` — `apply_delay()` |
| **Status** | Open |

**Description:**
`DelaySpec::LogNormal` and `DelaySpec::ChunkedDribble` fall through to `_ => 0` in `apply_delay`, producing no delay. Since `first_unsupported()` already blocks these delay types at stub creation, this dead code path is unreachable — but if `first_unsupported()` is ever relaxed, the silent no-op will cause confusion.

**Suggested Fix:**
Add an explicit `unreachable!()` or a `tracing::warn!` for unimplemented delay types:

```rust
DelaySpec::LogNormal { .. } | DelaySpec::ChunkedDribble { .. } => {
    tracing::warn!("Delay type not implemented; no delay applied");
    0
}
```

**Acceptance Criteria:**
- Unimplemented delay types produce a `WARN` log rather than silently no-oping.
- `first_unsupported()` continues to block these types at creation time.

---

### MP-026 — `simple_hash` Uses djb2 — Collision-Prone for Recording Dedup

| Field | Value |
|-------|-------|
| **Severity** | Low |
| **Category** | Correctness |
| **Location** | `crates/mockpilot-core/src/recording/mod.rs` — `simple_hash()` |
| **Status** | Open |

**Description:**
The recording deduplication hash uses a 64-bit djb2 variant. For large-scale recording sessions, the birthday-paradox collision probability over a 64-bit space is non-trivial (~50% at ~4 billion requests). Collisions cause legitimate requests to be silently dropped from recorded stubs.

**Suggested Fix:**
Use a high-quality non-crypto hash (e.g., `xxhash`, `ahash`) with at least 128-bit output or use `sha2::Sha256`:

```rust
use std::hash::{Hash, Hasher};
use ahash::AHasher;
fn simple_hash(data: &str) -> u128 { ... }
```

**Acceptance Criteria:**
- Hash function produces at least 128-bit output.
- Collision rate is negligible for expected recording volumes (< 1 million requests).

---

### MP-027 — Scenario `is_timed_out()` Ignores Time-Since-Creation

| Field | Value |
|-------|-------|
| **Severity** | Low |
| **Category** | Correctness |
| **Location** | `crates/mockpilot-core/src/scenario/mod.rs` — `is_timed_out()` |
| **Status** | Open |

**Description:**
`is_timed_out()` checks `last_transition_at` to determine timeout. If a scenario is started but never transitions (stays in "Started" state forever), `last_transition_at` is `None`, and `is_timed_out()` returns `false` regardless of elapsed wall-clock time. Stale "Started" scenarios accumulate without being cleaned up.

**Suggested Fix:**
Fall back to `created_at` when `last_transition_at` is `None`:

```rust
let reference_time = self.last_transition_at.unwrap_or(self.created_at);
reference_time + timeout_duration < Utc::now()
```

**Acceptance Criteria:**
- A scenario that has been in "Started" state longer than the timeout is treated as timed out.
- `is_timed_out()` returns `true` for a scenario with no transitions after the timeout expires.

---

### MP-028 — UI Hard-codes Sensitive Header List for Recording

| Field | Value |
|-------|-------|
| **Severity** | Low |
| **Category** | API / UX |
| **Location** | `ui/src/api/client.ts` — `startRecording()` |
| **Status** | Open |

**Description:**
The `startRecording` API call always sends `sensitiveHeaders: ['Authorization', 'X-API-Key']`. The user cannot add or remove sensitive headers from the UI. Headers like `Cookie`, `X-Session-Token`, or custom auth headers used by the target service will be recorded in plaintext.

**Suggested Fix:**
Add a "Sensitive Headers" multi-value input to the Recording panel in the UI and pass the user-configured list to `startRecording`.

**Acceptance Criteria:**
- The Recording panel has a configurable sensitive headers field.
- The field is pre-populated with `Authorization` and `X-API-Key` as defaults.
- The user can add and remove headers before starting a recording session.

---

### MP-029 — No Test Coverage for `UrlPattern::Url` (Full URL with Query String)

| Field | Value |
|-------|-------|
| **Severity** | Low |
| **Category** | Test coverage |
| **Location** | `crates/mockpilot-core/src/matching/` — test suite |
| **Status** | Open |

**Description:**
`UrlPattern::Url` is the only pattern type that matches against the full URL including query string. The `static_path()` helper for this variant splits on `?` to extract the path portion for trie insertion. There are no tests verifying that a stub with `UrlPattern::Url` correctly matches only requests with that exact query string.

**Suggested Fix:**
Add unit tests:

```rust
#[test]
fn url_pattern_full_url_with_query_string() {
    let pattern = UrlPattern::Url("http://example.com/api?foo=bar".into());
    assert!(pattern.matches("http://example.com/api?foo=bar"));
    assert!(!pattern.matches("http://example.com/api?foo=baz"));
    assert!(!pattern.matches("http://example.com/api"));
}
```

**Acceptance Criteria:**
- At least 3 tests cover `UrlPattern::Url` with and without matching query strings.
- `static_path()` for `Url(url)` is tested separately.

---

### MP-030 — No Integration Tests for Admin API HTTP-Level Behavior

| Field | Value |
|-------|-------|
| **Severity** | Low |
| **Category** | Test coverage |
| **Location** | `crates/mockpilot-admin/` — no `tests/` directory |
| **Status** | Open |

**Description:**
The admin API has no integration tests that spin up the axum router and exercise real HTTP requests. All current tests are unit tests on individual functions. Issues like routing conflicts, middleware ordering, JSON deserialization edge cases, and response codes on error paths cannot be caught without HTTP-level tests.

**Suggested Fix:**
Use `axum::test` or the `axum_test` crate:

```rust
#[tokio::test]
async fn create_stub_and_list_returns_it() {
    let app = admin_router(test_state());
    let client = TestClient::new(app);
    let res = client.post("/stubs").json(&stub_payload).send().await;
    assert_eq!(res.status(), StatusCode::CREATED);
}
```

**Acceptance Criteria:**
- At least one integration test per admin endpoint group (stubs, scenarios, journal, recording, system).
- Tests run in CI via `cargo test`.

---

*End of report. 30 issues found: 2 Critical, 8 High, 11 Medium, 9 Low.*
