# PLAN-09 follow-up: acknowledged-reset restart qualification

Date: 2026-12-27 (America/Chicago). No push, merge, deployment, release or live data access performed during this continuation.

## Source reconciliation

- Requested baseline: `1eabaa5f5b31e3aa09b0fca4fe63944b01f68765`. Its reset handler sequentially deleted contracts, stubs, journal and protocol stores before rebuilding the router; it did not stop recording. GitHub comparison establishes that it is an ancestor of the follow-up baseline (eight commits ahead).
- [PR #4](https://github.com/mockagents/mockpilot/pull/4), **already merged** as `4159964761b3d2bf581f83226e9af9eb7bb21abb`, implements the previously requested production fix. It is not a change made in this session.
- Follow-up patch base: `3ca159b9a20e8529285f294b72e5b29cb205b95a` (two commits after PR #4 merge). The patch is against this ref, not the older reported merge SHA.
- Exact source verification: GitHub connector fetched the relevant UTF-8 files pinned to the follow-up base; each was hashed as a Git blob and compared to the returned blob SHA. A full clone was blocked by certificate verification; TLS verification was not disabled. A local Git index of the verified subset was used to generate and check the patch, without creating a repository commit or pretending to have the complete checkout.

## Implementation already present on main

| Contract | Current mechanism |
|---|---|
| No old admitted writes survive a successful reset | Single Storage admission gate covering both listeners; mock operations hold the read guard through their writes, admin mutations use the exclusive guard. Admitted work continues on HTTP caller cancellation. |
| Known SQL failure cannot leave later stores cleared | SQLite IMMEDIATE transaction; PostgreSQL transaction with table locks; seven stores cleared together and scenario definitions retained and reset to Started. |
| Recording and old stream isolation | Clear recording state, deduplication and session redaction only after SQL commit; retain configured base redaction; invalidate old SSE and WebSocket generations. |
| Restart | Existing test reopens persistent storage and reconstructs the router; memory fresh instance starts empty. |
| Confirmation and contract cleanup | Existing explicit confirm requirement, sanitized error response and contract deletion retained. |

No additional production-code defect within the agreed single-server/known-statement-failure contract was established during review. The new patch fixes a **qualification gap** rather than reimplementing or changing the merged reset algorithm.

## Current hosted evidence (read-only observations)

| Revision | Implementation CI push run | Result |
|---|---|---|
| PR #4 merge | [52176188768](https://github.com/mockagents/mockpilot/actions/runs/52176188768) | All seven jobs succeeded |
| Follow-up base | [52193120061](https://github.com/mockagents/mockpilot/actions/runs/52193120061) | All seven jobs succeeded |

For both runs the three Rust OS jobs (Ubuntu, Windows, macOS), PostgreSQL service job, packaged job, UI and client job completed successfully. Individual PostgreSQL steps for fresh migrations/reopen and transactional reset/concurrent recording/reopen succeeded. The packaged job built the image, seeded all eight collections, and confirmed immediate reset on the default SQLite backend. Docs push runs [52176188790](https://github.com/mockagents/mockpilot/actions/runs/52176188790) and [52193120056](https://github.com/mockagents/mockpilot/actions/runs/52193120056) also succeeded. These are live GitHub records for **pre-patch code**, not local executions or a pass for the new changes.

The earlier source-level qualification records 398 default tests passed, 397 all-feature tests passed twice with two opt-in PostgreSQL tests separately exercised, including a real disposable PG 16.2 cluster. See [original evidence](PLAN09_RESET_ISOLATION_2026-12-27.md).

## Follow-up patch

1. Extend the actual admin route regressions (existing memory failing-adapter case plus SQLite/PostgreSQL late failure cases) to verify session-specific header redaction and deduplication survive a rejected reset; no recording-stopped event on failure.
2. Extend the shared deterministic concurrent-reset test to verify exactly one recording-stopped event on an active reset, and no duplicate on an inactive reset whose caller disconnects. Existing recording upstream, queued requests, SQL trigger rollback and restart assertions remain intact.
3. Extend `scripts/verify_storage_persistence.py`: activate a synthetic recording session without proxying any requests, verify false confirmation leaves the eight stores and session identical, verify full cleared recording state after confirmed reset, then record a success receipt. New `verify-reset` stage checks success evidence, verifies an exact post-reset snapshot after restart (or all-empty memory), checks recording stopped and confirms old HTTP/SSE routes return 404. It does not invoke another reset; the fresh route probes can legitimately add journal entries after the empty snapshot was verified.
4. Add `scripts/qualify_reset_restart.sh`: resolve the already-built local image by immutable ID, refuse remote Docker contexts, create unique owned containers and network with loopback ephemeral host ports and synthetic keys. For each of memory, SQLite and PostgreSQL, seed all eight stores, confirm reset, force-kill the **app after acknowledgement and state verification** (exit 137 required), restart the same container, and verify the reset snapshot/old routes. PostgreSQL runs in a new dedicated container on the private Docker network without a host database port; its database is not restarted by the app kill. SQLite retains its owned app volume; memory must lose the retained scenario definition on process restart. Capture logs and remove only created resource IDs; preserve original failures.
5. Add 17 verifier/orchestration regression tests and wire a twice-repeated runner gate and the actual packaged restart matrix into CI. The existing Rust skip policy and service gates are unchanged.

## Checks executed in this continuation

| Check | Actual result |
|---|---|
| New verifier tests against a loopback synthetic HTTP peer (13) and fake Docker orchestration subprocesses (4) | 17 passed in each of two final runner rounds |
| Existing qualification policy tests | 10 passed per round, twice |
| Existing smoke lifecycle tests | 5 passed per round, twice |
| Total final runner assertions | 32 tests per round, 64 test executions; no failures or skips |
| Python syntax and workflow YAML parse; Bash syntax | pass |
| Git patch whitespace, applicability to verified base subset, and byte-for-byte application | pass (delivery verification) |
| Rust format, compile, Clippy, strengthened Rust regressions | **Not run**: no Rust/Cargo toolchain in this environment |
| Actual packaged memory / SQLite / PostgreSQL force-restart matrix | **Not run**: no Docker/Podman or built MockPilot binary here |
| Current-session real PostgreSQL/SQLite Rust fault test | **Not run**: no Cargo or PostgreSQL server; historical hosted/local results are separate |

The runner's raw results show revision "unknown" because the local verified subset has an index but no Git HEAD; use the pinned GitHub baseline and delivered source manifest instead. The synthetic HTTP peer and fake Docker CLI tests only verify harness behavior and negative evidence (resurrection, rejected reset mutation, stale routing, retained recording, wrong kill status, preserved primary failure and owned-resource cleanup). They are not backend runtime qualification. No external upstream or live data was used.

## Reproduce on an isolated qualified runner

Apply the patch to `3ca159b9a20e8529285f294b72e5b29cb205b95a` in a fresh clone or worktree, not to a deployed tree. Check for main changes before applying to a different revision.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test -p mockpilot-admin --locked --test api_contract plan09_
cargo test -p mockpilot-admin --locked --test api_contract reset_contract_storage_errors
python scripts/validate_backlog.py --checks reset-restart-regressions gate-regressions smoke-lifecycle --repeat 2
python scripts/validate_backlog.py --checks rust --repeat 2
# Explicitly set MOCKPILOT_TEST_POSTGRES_URL to an owned disposable DB only.
cargo test -p mockpilot-admin --features postgres --locked --test api_contract plan09_postgres -- --ignored
cargo test -p mockpilot-storage --features postgres --locked --test postgres_migrations -- --ignored
# On an isolated Docker host, build and run a new local image (nothing published).
docker build -t mockpilot-plan09-local -f docker/Dockerfile .
mkdir -p target/packaged-validation
bash scripts/qualify_reset_restart.sh mockpilot-plan09-local target/packaged-validation/reset-restart-1
bash scripts/qualify_reset_restart.sh mockpilot-plan09-local target/packaged-validation/reset-restart-2
```

For Postgres, existing service tests explicitly create a random schema and require an owned test service; the shell wrapper creates a separate disposable database container for the packaged matrix. Never supply live connection strings. Inspect each backend's kill receipt, before/after snapshots, restart receipt and server logs.

## Acceptance / remaining boundaries

- The new tests and all CI gates must pass against the actual patch before marking the follow-up qualified. Do not interpret a synthetic test or previous CI pass as such.
- SQLite/PostgreSQL: seven cleared stores; scenario definitions, state and exact post-reset timestamps preserved through app restart. Memory: seven cleared stores immediately, retained Started scenario immediately, then an entirely empty new process. All backends: no active recording or old route after restart; no unexpected recording-stopped event on failure/inactive reset.
- A process kill after an HTTP 200 and state verification is **not** a deterministic kill mid-transaction or proof of indeterminate-commit recovery. These remain open (including connection loss during PostgreSQL commit, database-server/power-loss durability, external writers, multiple server processes and sustained contention). Native protocol completeness remains separate.
- Keep PLAN-09 partial. Contract cleanup and scenario semantics are not modified. No production push/merge or live changes authorized in this continuation.


## Publication continuation — 2026-12-28

- The saved December 27 patch (SHA-256 `d6aadf96afc8622998a297fd5ed1c340228488b31c534ebd860fa2f94c628ad8`) was recovered and verified.
- Publication base: main `d0eeb2e06774d521de4137ade5ac9952a02952fa`. The intervening commit changed only README and three screenshots. The six original modified-file blob IDs were identical to the patch base; the three new files were absent. The patch applied cleanly without resolution.
- [Main push Implementation CI run 52222790254](https://github.com/mockagents/mockpilot/actions/runs/52222790254) completed all seven jobs successfully. This is baseline evidence only.
- Repeated the local regression gates on the rebased source: 17 reset-restart verifier/orchestration tests, 10 gate-policy tests and 5 smoke lifecycle tests per iteration, two iterations, **64 test executions passed**. Python and Bash syntax, workflow YAML parse, and patch whitespace checks passed. Cargo and Docker remain unavailable locally, so the strengthened Rust tests and actual packaged matrix still require hosted CI.
- Publication is scoped to a new feature branch for review; main and live data remain untouched. Do not mark PLAN-09 fully qualified until the hosted gates for the new commit are observed. The earlier December 27 section records the patch-only session, not this publication.
