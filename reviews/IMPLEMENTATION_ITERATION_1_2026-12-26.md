# Implementation iteration 1: developer preview foundations

Date: 2026-12-26 (America/Chicago). Branch: `feat/backlog-iteration-20261226`.

This iteration closes several specific workflow defects and adds repeatable qualification. It does not declare the original feature backlog complete or establish a production release. The original working tree was preserved; implementation happened in `C:/workspace/mockpilot-backlog-20261226`.

## Delivered slices

| Package | Implemented and checked | Remaining boundary |
| --- | --- | --- |
| PLAN-01 | Tracked execution backlog, dated product review, and audit of all 20 original stories plus missing workflows | Maintainer ownership, release capability manifest and legacy-ledger reconciliation remain |
| PLAN-02 | Locked Rust, UI, SDK and packaged CI gates; repeated local runners; preserved logs; pipeline failures propagate through `tee`; post-reset full suites and both backend images qualified | Hosted OS matrix has not run; explicit enforcement of unexpected skips remains |
| PLAN-03 | Canonical tagged JSON fixtures, assigned IDs for minimal HTTP creates, batch envelopes and validation tests on actual routes | Publish the complete versioned schema, error/casing coverage and compatibility policy |
| PLAN-04 | Defaults < TOML < environment < explicit CLI; selected configuration file; ports, storage, journal and proxy settings; authenticated import/export on custom admin URLs; unsupported settings and startup failures are explicit | Supported configuration slice is complete. Health still reports only `status`; complete operational mode metadata and broader deployment qualification remain |
| PLAN-05 | Embedded asset prefix/deep links; same-origin API and WebSocket paths on custom ports; tab-scoped key entry; bounded first-message browser WebSocket auth; legacy header-auth stream preserved | Full browser interaction/accessibility qualification and packaged platform matrix remain; mock request events are a separate PLAN-13 gap |
| PLAN-06 | One rebuilt image with embedded UI and PostgreSQL support passes SQLite and PostgreSQL health, non-root, smoke, eight-store persistence and confirmed-reset checks in isolated namespaces; all four wrappers set container bind explicitly | All four actual Testcontainers startup lifecycles, supported host mappings and wider platform qualification remain |
| PLAN-07 | All four SDKs translate native/convenience definitions consistently and pass the shared happy-path workflow against an authenticated running server on custom ports | Full update/error/invalid-auth matrix, minimum language/runtime versions, package publication and wrapper startup qualification remain |
| PLAN-08 | Imported path templates are callable; actual route test and binary smoke exercise them; UI normalizes `stubs_created` to its displayed count | Query/header constraints are still generated as empty maps; add importer no-partial-write tests for malformed specifications before closing this package |
| PLAN-09 | Confirmed reset now deletes contracts as well as HTTP/protocol stubs and journal; retained scenarios return to Started; memory/SQLite route regressions and both backend image reset probes pass | Recording/session state, atomic isolation, in-flight completion and failure recovery remain |
| PLAN-10 | Empty repeating SSE is rejected; legacy empty streams terminate safely; repeating zero-delay stream yields; focused tests added | Cancellation, slow consumers and general connection/event/body bounds remain |
| PLAN-11 | Root quickstart, supported limitations, configuration and deployment guidance updated | License/package-identity consolidation and contributor/support policy remain |

Additional corrections were necessary during qualification:

- PostgreSQL startup failed on fresh databases because migration DDL batches used prepared execution. The migration execution now supports multi-statement batches; a service-backed regression creates all eight tables and reopens a persisted HTTP stub.
- Exact near-match edit distance trims equal byte prefixes and suffixes before dynamic programming and allocates its rows for the shorter remainder. The original normalization and byte-level semantics are retained. A full-matrix oracle compares 7,225 ordered pairs, including UTF-8 byte boundaries; large substitution/insertion/deletion cases are checked in both directions. This optimization does **not** establish a general runtime bound for unrelated large inputs.

## Observed validation

Counts below describe the logs inspected for this report. Focused tests included in a workspace suite are not additional unique tests. Local Rust versions were 1.96.0 on Windows and 1.96.1 in the resolved Linux `rust:1.96-bookworm` image; hosted CI pins 1.96.0 and requires a separate hosted run.

| Check | Observed result | Evidence |
| --- | --- | --- |
| Windows default-feature Rust workspace | Post-reset run: 378 passed, 0 failed, 0 ignored, including all three new reset regressions | `target/backlog-validation-reset-windows/workspace-tests-20261226T213914Z.log` |
| Linux all-feature Rust workspace | Post-reset command succeeded twice: 377 passed, 0 failed, 1 expected opt-in PostgreSQL test ignored per run | `target/backlog-validation-reset-linux/results.json`, `01-rust.log`, `02-rust.log` |
| PostgreSQL service regression | 1 passed, 0 failed, 0 ignored against disposable PostgreSQL 16 | `target/backlog-validation-postgres/service-regression.log` |
| Linux all-feature Clippy | Post-reset all-target/all-feature run passed with warnings denied | `C:/workspace/mockpilot-toolcache/linux-clippy-reset-final.log`; `target/backlog-validation-reset-linux/final-gates.json` |
| Rust formatting | Post-reset `cargo fmt --all -- --check` passed | `target/backlog-validation-reset-linux/final-gates.json` |
| UI production build and integration checks | Two successful runs; 6 tests per run, no skips | `target/backlog-validation-ui/results.json`, `01-ui.log`, `02-ui.log` |
| Admin routing/WebSocket authentication | 4 focused tests passed, including missing/wrong/malformed keys, actual timeout, pre-auth event exclusion and legacy header clients | `crates/mockpilot-admin/src/routes.rs`, `websocket.rs`; also included in successful workspace logs |
| Four SDKs against one owned authenticated server | Python 25 passed; Node 2 passed; Go all tests including service conformance passed; Java 3 passed. No service-suite skips | `target/backlog-validation-clients/results.json`, language logs and `runner.log` |
| Windows binary lifecycle before contract-reset correction | Runner-qualified binary passed two cycles: native API, OpenAPI, UI assets/deep link, key enforcement, real CLI import/export, SQLite restart persistence and HTTP reset; owned PIDs and exits retained | `C:/workspace/mockpilot-toolcache/windows-smoke-qualified.log`; `target/backlog-validation/smoke/1798319974265070600/` |
| Smoke runner failure paths | Five tests passed twice, using owned child processes for readiness failures, post-readiness errors and CLI timeout; combined cleanup errors preserved | `target/backlog-validation-smoke-lifecycle/results.json`, `01-smoke-lifecycle.log`, `02-smoke-lifecycle.log` |
| Final SQLite image | Two smoke cycles; non-root UID 10001, writable data volume and health check; all eight stores survive restart and replacement; confirmed reset clears seven stores and retains Started scenarios; owned-resource cleanup passed | `target/backlog-validation-sqlite-image/qualification-summary.json`, `results.json`, `restart-readonly.json`, `persistence-result.json`, `reset-result.json`, `commands.jsonl` |
| Final PostgreSQL image | Two smoke cycles; non-root/custom-port health; exact eight-store persistence across app replacement and scenario/HTTP/SSE replay; reset passed; another app replacement preserved the exact post-reset state; cleanup passed | `target/backlog-validation-postgres-reset/final/persistence-result.json`, `reset-result.json`, `reset-durability-result.json`; `image-qualified.json`, `cleanup.json` in its parent directory |
| Isolated Python checkout | Unit/wire runner succeeded twice with local `PYTHONPATH` and ambient service URLs removed | `target/backlog-validation-python-isolated/results.json` |
| Workflow/script checks | YAML parsing, Python syntax, hard-gate configuration, explicit Bash pipeline behavior and `git diff --check` passed | `.github/workflows/ci.yml`, `scripts/validate_backlog.py`, `scripts/smoke_backlog.py` |

Both final Linux workspace runs explicitly ignored the opt-in PostgreSQL service regression because the ordinary workspace command does not supply a database. The separate disposable PostgreSQL service run passed that test, and the final PostgreSQL image was also exercised against a real database. Ordinary all-feature compilation is not itself database integration evidence. An initial SDK runner attempt failed to launch Python; its evidence remains under `target/backlog-validation-clients/attempt-1/`. The corrected service run passed all four suites.

A later Windows smoke attempt failed when CLI import exceeded the 15-second subprocess deadline; temporary-directory deletion then raised `WinError 32` for `server.log` and obscured the primary error. The lock holder was not established. The corrected runner stores logs outside the temporary database directory, records owned process PIDs/exits, stops children on every readiness/workflow failure, and reports both primary and cleanup errors. The CLI process bound is now 45 seconds while its HTTP request limit remains 5 seconds. Five lifecycle regressions passed twice and the runner qualification rerun passed both cycles. The original failed attempt remains in `C:/workspace/mockpilot-toolcache/windows-smoke-final.log`.

The final qualified application image for both storage backends is `b3ef8e7c083802515f3cc057a005fb163fc9c9fa4605a8947edca8350afaa878`. The successful build is recorded in `C:/workspace/mockpilot-toolcache/image-reset-final.log`. SQLite retained its named data volume across restart and app replacement; PostgreSQL retained its separate database storage while app containers and their local data volumes were replaced. Eight-store persistence snapshots matched, with actual serving checks for scenario/HTTP and SSE. PostgreSQL additionally preserved the exact post-reset empty-store/Started-scenario snapshot across another app replacement. SQLite image persistence was checked before reset and reset was checked immediately; durable SQLite contract deletion is separately proven by the route test reopening its database. No post-reset SQLite image restart is claimed. All package probes used isolated owned network namespaces; host-published port mapping remains unqualified.

Validation was performed during implementation and then separated into local commits. Earlier JSON reports retain their original base revision and dirty-file inventory. The final post-reset source gate receipt is `target/backlog-validation-reset-linux/final-gates.json`; `qualified-working-tree.json` in that directory records source hashes. Those gates ran from base commit `9f50cc9` with the reset correction present, later committed as `e6af655`; cached-build support is `512f62a`. `target/backlog-validation-reset-linux/committed-source-verification.json` confirms the six implementation files at `512f62a` match the qualified source hashes. Documentation changes are not a claim that every final commit independently ran hosted CI. Raw evidence remains in ignored local build directories and should be retained with any release qualification record.

## Qualification status and remaining boundaries

<!-- FINAL_PACKAGED_QUALIFICATION: update only after observed results and evidence paths exist. -->

| Check | Status at report preparation | Evidence or remaining requirement |
| --- | --- | --- |
| Final image with SQLite | Passed scoped local qualification on the rebuilt image | `target/backlog-validation-sqlite-image/results.json`: smoke, health/non-root/writable volume, restart/replacement persistence, immediate reset and owned-resource cleanup |
| Final image with PostgreSQL | Passed scoped local qualification on the rebuilt image | `target/backlog-validation-postgres-reset/`: smoke, health/non-root, eight-store persistence, confirmed reset, post-reset replacement durability and cleanup |
| Host-published Podman ports | Blocked in this Windows environment by a netavark networking error | Successful intended host mapping on a supported runtime; namespace-only checks must not be reported as host-publishing evidence |
| Windows all-feature build/tests | Blocked by Defender rejecting a SQLx macro DLL (`os error 225`) | A permitted clean Windows all-feature run; Defender was not disabled. Linux all-feature success is recorded separately |
| Hosted CI | Authored, not observed | Successful branch/PR checks on the supported OS matrix and packaged job artifacts |
| Node SDK dependency audit | 10 reported advisories awaiting triage | Classify reachability and severity, update affected dependencies or document a justified disposition, then re-audit |

The SQLite qualification stage found that confirmed reset retained contracts despite the previous comment claiming they were cleared. The defect was corrected by deleting contracts through the existing store interface after confirmation, before HTTP/router mutation. Three route regressions cover memory and durable SQLite cleanup, preserved scenario definitions, missing/false confirmation, list/delete failures and error redaction. They passed in the final Windows and Linux workspaces, and both rebuilt backend images passed the new reset probe. The earlier-image failure remains in `target/backlog-validation-postgres-reset/old-image-reset-failure.log`. This specific contract-cleanup defect is closed; PLAN-09 stays open for recording/session handling, concurrency and partial-failure recovery.

The packaged CI job builds the image, performs authenticated smoke twice, seeds all eight stores and verifies confirmed reset against default SQLite, then runs the four SDK suites sequentially. Explicit Bash pipeline handling preserves failures; logs are captured and the owned container is removed on failure. The CI seed/reset steps check immediate reset, while manual qualification separately records restart/replacement persistence. A separate PostgreSQL service job runs the opt-in migration/reopen regression. These authored gates do not constitute an observed hosted pass.

## Source increments

The following local source commits existed before the final documentation commit. Gate receipts preserve the tested working-tree state and image identity.

| Commit | Change |
| --- | --- |
| `abc0080` | docs: establish audited product backlog and delivery plan |
| `47b3002` | fix: preserve reset confirmation and actionable stub validation |
| `1c8daa7` | chore: exclude generated Python and TypeScript build files |
| `a659946` | style: normalize Rust formatting for the CI gate |
| `de0dcfb` | feat: wire configuration and authenticated admin workflows |
| `cda0c8a` | fix: serve imported path templates and validate SSE streams |
| `713b91a` | perf: trim shared affixes in exact near-match distance |
| `4f9a79a` | fix: execute PostgreSQL migration batches without preparation |
| `8f7951a` | fix: align four clients with the native admin contract |
| `9f50cc9` | build: add packaged runtime and repeatable qualification gates |
| `e6af655` | fix: clear contracts during confirmed reset |
| `512f62a` | build: allow cached container qualification builds |

## Publication scope

The authorized destination is `https://github.com/mockagents/mockpilot`. Authenticated Git access and write permission were verified, and the destination had no branches. Initial publication targets `main` and `feat/backlog-iteration-20261226` at the same tested snapshot, preserving the existing Git history. No release tag, package or container image is published in this iteration. Hosted CI is not part of the observed local evidence above; check the exact remote commit for its current status.

## Next acceptance work

1. Observe hosted CI for the published source snapshot, qualify host-port mappings and all four real Testcontainers startup lifecycles, and retain the recorded local image evidence.
2. Complete the versioned admin schema and all-client negative/update contract matrix; test minimum supported toolchains.
3. Close OpenAPI query/header import behavior and malformed-spec atomicity, then qualify reset/session concurrency and request verification.
4. Triage dependency advisories and finish OSS identity/license decisions before presenting the work as a release.

See [BACKLOG.md](../BACKLOG.md) for current package status and [the original delivery plan](PRODUCT_REVIEW_AND_DELIVERY_PLAN_2026-12-26.md) for the full acceptance contract. No original story is closed by this report solely because a focused defect was corrected.
