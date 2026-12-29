# PLAN-09 reset/session isolation qualification

Date: 2026-12-27. Baseline: `14b489c9e9d5dbdbd288ba313cb2c5494d181e44` (current main when implementation began). The reported merge `1eabaa5f5b31e3aa09b0fca4fe63944b01f68765` is an ancestor; the sequential reset handler was still unchanged on the baseline.

## Verified defects and contract

- Before the fix, HTTP matching released its router lock before journal, scenario, hit-count and recording writes. A reset could finish before those writes; memory's update is an upsert, so an old matched stub could even be resurrected. Admin storage mutations and router updates could interleave with reset.
- The previous route deleted contracts and then independently cleared other stores; a later error could leave persistent state partially cleared and the router stale. Recording state, session-specific redaction and processor deduplication history survived.
- Mock WebSocket upgrades captured a stub and could append journal entries after the HTTP upgrade finished; repeating SSE streams could continue using an old stub.

## Implementation and boundaries

Both production listeners share one admission gate through their shared Storage. Auth remains outside the gate. JSON-bearing admin requests are buffered with the existing body limit before admission. Mock operations hold a shared guard from matching through final storage writes; admin mutations are exclusive, including reset and recording start/stop. Admin reads cannot observe the intermediate reset state. The lock is FIFO/write-preferring. Admitted request tasks finish independently of caller cancellation, because dropping an async wait cannot cancel an already running SQLite blocking write.

Reset retains the existing explicit confirmation and sanitized error responses. The built-in memory stores operate under the exclusive gate and their deletions/state reset are infallible in normal use. Contract adapter errors are still handled before clearing other memory stores. SQLite uses an IMMEDIATE transaction; PostgreSQL uses one transaction with write-conflicting table locks. All seven deletions (contracts, HTTP stubs, journal, SSE/WebSocket/GraphQL/gRPC stubs) and scenario updates are part of that transaction. Scenario JSON and SQLite indexed state/timestamp columns agree. Scenario definitions, namespaces, states, transitions and timeout configuration remain; only current state and last transition time change.

Only after persistence succeeds, rebuild the router empty, stop recording, reset deduplication, remove session-sensitive headers (preserve configured base headers), and publish a new streaming generation. Starting a fresh recording session also clears previous dedup signatures. Existing WebSocket/SSE streams terminate, and old socket journal writes are checked under the gate. A known SQL statement failure rolls back and leaves router/session state unchanged for retry.

Scope: single MockPilot server sharing one Storage. Direct custom store replacement, external database writers and separate server processes do not participate in the gate; no multi-instance guarantee. Ordinary in-memory reset has no later storage-failure point, so its negative regression injects contract adapter errors before mutation; it is not a claim of arbitrary third-party memory-store transactions. An indeterminate SQL commit due to lost connection, process kill during reset, distributed coordination, performance under sustained load and new packaged image qualification remain unverified. Draining admitted requests can wait for configured response/proxy delays and database lock waits; no bytes already sent to a client can be recalled. New requests after admission reopens may legitimately create journal/stub state. Restart tests reopen the backing store and rebuild the router in a fresh application state, not a forced process crash.

## Deterministic regression matrix

| Case | Memory | SQLite | PostgreSQL |
| --- | --- | --- | --- |
| Existing confirmed contract cleanup, preserve scenario definitions | pass | pass, reopen | pass, full reset/reopen |
| Blocked recording upstream, disconnect admitted caller, matched request and queued admin create | pass | pass | pass |
| Empty seven stores and retained Started scenario; post-reset requests match only new data | pass | pass | pass |
| Old SSE and real WebSocket connections terminate; no old journal entries | pass | pass | pass |
| Session dedup and redaction overrides clear; base redaction remains | pass | pass | pass |
| Cancel admitted reset caller while publication blocked; reset still completes | pass | pass | pass |
| Storage failure returns sanitized 500, preserves router/recording/session | injected contract-list/delete errors | scenario UPDATE trigger after all deletes | scenario UPDATE trigger after all deletes |
| Verify rollback through reopened storage, remove fault, retry successfully | new memory instance is clean; no persistent failure path | pass | pass |
| Incomplete admin upload cannot hold reset gate | pass (shared middleware) | same code path | same code path |

The concurrent test polls pending futures and uses notifications from a disposable loopback upstream and a held router lock, rather than a timing-based sleep. The test waits for the upstream, cancels its caller, confirms the read gate is still held, admits a matched request, queues reset and a later create, then releases the work. SQLite owns a unique temporary file with sidecar cleanup. PostgreSQL requires explicit opt-in and creates a random isolated schema, verifies the search path, and drops only that schema. Local PostgreSQL ran inside a new temporary TCP-only 16.2 cluster, stopped and removed after the tests; no live data was accessed.

## Observed local checks

Rust 1.96.0; Linux x86-64; locked dependencies. All counts are actual harness totals.

| Gate | Result |
| --- | --- |
| `cargo fmt --all -- --check` | PASS |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | PASS |
| `cargo test --workspace --locked` | 398 passed, 0 failed, 0 ignored |
| `cargo test --workspace --all-features --locked` (run 1) | 397 passed, 0 failed, 2 opt-in PostgreSQL tests ignored |
| Same (run 2) | 397 passed, 0 failed, 2 opt-in PostgreSQL tests ignored |
| `cargo test -p mockpilot-admin --all-features --locked --test api_contract plan09_postgres -- --ignored` (two runs in owned PG 16.2) | 1 passed each run, 0 failed |
| `cargo test -p mockpilot-storage --features postgres --locked --test postgres_migrations -- --ignored` | 1 passed, 0 failed |
| `git diff --check` | PASS |

Set `MOCKPILOT_TEST_POSTGRES_URL` only to an owned disposable PostgreSQL service before the explicit ignored-test commands. The hosted CI PostgreSQL job now runs the new opt-in admin reset suite in addition to the migration test. No hosted CI, packaged image, Windows/macOS run or live deployment is claimed by these local results.

During iteration, three pre-existing SSE tests initially failed because closing the watch sender when the last storage owner dropped was confused with a reset. The stream was corrected to terminate only on a successful reset notification and the full suites passed twice afterward. An initial local PG setup lacked permission for a Unix socket, and a subsequent separately started process was reaped by the execution environment (PoolTimedOut). The final PG tests used TCP-only startup and test execution within the same disposable process session and passed twice. No assertion was removed or weakened.

## Follow-up release gate

- Observe PR CI including Windows/macOS and the dedicated PostgreSQL service job.
- Rebuild SQLite/PostgreSQL packaged images and rerun owned smoke, persistence/replacement and reset qualification; include a real process-kill/restart probe around transaction commit.
- Exercise latency/resource limits under sustained long delays, lock contention and multiple connections. Explicitly keep multi-instance router/session coordination and ambiguous commit recovery open under PLAN-15. Do not publish a release based on this source-only qualification.


## Later hosted evidence and follow-up

The local qualifications above remain historical. PR #4 merged at
`4159964761b3d2bf581f83226e9af9eb7bb21abb`. Its push
[Implementation CI run 52176188768](https://github.com/mockagents/mockpilot/actions/runs/52176188768)
and the later main SHA `3ca159b9a20e8529285f294b72e5b29cb205b95a` push
[run 52193120061](https://github.com/mockagents/mockpilot/actions/runs/52193120061)
both completed successfully. All seven jobs succeeded: the three Rust OS
matrix jobs, dedicated PostgreSQL, packaged, UI and clients. The packaged
step covered immediate reset of SQLite (the image's default backend), not
a forced restart or the packaged PostgreSQL/memory matrix. The separate
[follow-up qualification](PLAN09_RESET_RESTART_FOLLOWUP_2026-12-27.md)
records new local verifier checks and the pending packaged and Rust changes.
