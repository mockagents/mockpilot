# MockPilot implementation backlog

This file is the current execution queue. The dated product review and original-story audit remain evidence snapshots. A work package stays open until all its acceptance criteria are met; a passing unit test alone does not close a product feature.

The missing conversation was recovered from intact source history and evidence. Start with the [session recovery checkpoint](reviews/SESSION_RECOVERY_2026-12-26.md) for the verified checkout, preserved work, and resumed tasks.

## Recovered continuation: 2026-12-26

PLAN-02 now rejects unexpected ignored Rust tests, missing/nonempty test evidence and filtered runs, and records policy failures even when Cargo exits zero. Nine runner regressions passed twice. PLAN-08 now imports supported required/optional scalar query and header constraints with inheritance/overrides and local references; malformed or unsupported parameter definitions fail before storage/router changes. Optional matching also fixes absent-value logical combinators in PLAN-19. Actual HTTP-handler and unchanged-store regressions pass. Full specification conformance and storage-failure atomicity remain open.

Final continuation gates: Windows default workspace **387 passed, 0 failed, 0 ignored**; Linux all-feature workspace **386 passed, 0 failed, 1 explicitly allowed PostgreSQL opt-in ignore**, twice; formatting and all-feature Clippy with warnings denied passed. See the recovery checkpoint for exact evidence and publication state. Earlier image/UI/SDK qualification below remains the previous iteration's scoped evidence, not a new execution against the continuation.

## PLAN-08 continuation: 2026-12-27

Baseline: `main` at `deafa0a408395174803a0394534078102ebc5d5d` (PR #1, first parent recovered snapshot `4745fc207ab9a7a784bcc9c01f9fa4a13407baa3`). The prior scalar constraint implementation is retained. The strict importer now returns an error instead of silently omitting a supported operation with no response or an unresolved/cyclic selected response reference; unsupported path-item references and unresolved top-level JSON response schema references are rejected. Local response/schema reference chains and HTTP header token validation are covered. Best-effort library generation and existing literal/template routing remain distinct and unchanged in intent.

New regression coverage: five generator/parameter unit tests, two admin API integration tests (memory and SQLite malformed document, SQLite second-write trigger rollback and retry/reopen), extension of the existing opt-in PostgreSQL migration test with multi-write rollback, and packaged/binary smoke checks for query/header routing, rejected-import unchanged IDs/routes and restart persistence.

**Evidence from this continuation:** Python syntax compilation passed; qualification-runner tests passed 9/9 twice, smoke-lifecycle tests passed 5/5 twice. These are harness checks, not Rust or server execution. Cargo gate could not start (Cargo absent); rustfmt/Clippy, all Rust regressions, PostgreSQL and actual packaged/binary HTTP smoke are unverified until executed on a qualified runner. Direct Git clone failed certificate validation; source files were retrieved via GitHub and checked against the exact baseline blob IDs. Hosted Implementation CI is active but no push run was observed for the baseline. Prior recovered test receipts below are historical only.

PLAN-08 remains partial pending execution of the new regressions. Full OpenAPI validation (including nested/unselected schema and response semantics) belongs to PLAN-18; cancellation/crash recovery and concurrent mutation ordering remain open in PLAN-15.

## Iteration 1: establish a usable developer preview

Branch: `feat/backlog-iteration-20261226`. The implementation uses an isolated checkout to preserve the original working tree. Existing reviewed reset/error fixes are preserved in a separate commit. Generated caches and bytecode are excluded from new source commits.

Completed slices cover canonical API fixtures and assigned IDs, supported configuration and authenticated CLI clients, embedded UI routing/auth, imported path templates, SSE empty-stream safety, four-client payload alignment, PostgreSQL migration execution, confirmed contract cleanup, both-backend image qualification, and exact near-match distance optimization. See [the iteration report](reviews/IMPLEMENTATION_ITERATION_1_2026-12-26.md) for observed evidence and pending qualification. No complete work package or original feature story is closed by these slices.

## Queue

| ID | Priority | Work package / suggested owner | Status |
| --- | --- | --- | --- |
| PLAN-01 | P0 | Canonical backlog and capability manifest / PM + maintainer | Partial: audit and queue recorded |
| PLAN-02 | P0 | Reproducible CI baseline / build + QA | Partial: local gates and skip enforcement pass; hosted matrix pending |
| PLAN-03 | P0 | Versioned admin schema and common fixtures / backend + DX | Partial: native fixtures and ID/route tests |
| PLAN-04 | P0 | Runtime configuration and honest startup / backend | Partial: supported configuration/CLI slice complete |
| PLAN-05 | P0 | Packaged UI, auth and custom ports / frontend + backend | Partial: embedded origin and auth slice complete |
| PLAN-06 | P0 | Docker and Testcontainers connectivity / build + DX | Partial: SQLite/PostgreSQL images qualified; wrappers pending |
| PLAN-07 | P0 | Four-client API conformance / DX | Partial: four-SDK happy-path service contract complete |
| PLAN-08 | P0 | OpenAPI callable-path and API-result fixes / backend + frontend | Partial: callable paths/count and supported scalar constraints; strict import/rollback regressions added, qualification pending |
| PLAN-09 | P0 | Reset/session isolation / backend + QA | Single-instance isolation implemented; local and hosted Rust/PostgreSQL plus packaged SQLite immediate reset qualified; new forced-restart matrix pending |
| PLAN-10 | P0 | Streaming validation and resource bounds / backend | Partial: SSE empty/repeat safety fixed |
| PLAN-11 | P0 | OSS onboarding and claim correction / maintainer + PM | Partial: onboarding/claims updated; OSS policy pending |
| PLAN-12 | P1 | Request verification and scoped journal / backend + DX | Pending |
| PLAN-13 | P1 | Reliable live inspection / backend + frontend | Pending |
| PLAN-14 | P1 | Safe, reproducible recording / backend + frontend | Pending |
| PLAN-15 | P1 | Storage and concurrency guarantees / backend + QA | Partial: persistence/reset slice qualified; concurrency pending |
| PLAN-16 | P1 | Trustworthy contract workflow / backend + frontend | Pending |
| PLAN-17 | P1 | Scenario and authoring UX / frontend + backend | Pending |
| PLAN-18 | P1 | OpenAPI conformance and deterministic data / backend | Pending |
| PLAN-19 | P1 | Qualified matching/response parity / backend | Partial: exact-distance optimization; parity pending |
| PLAN-20 | P1 | Repeatable releases and measurements / build + QA | Pending |
| PLAN-21 | P2 | Native gRPC / protocol specialist | Pending |
| PLAN-22 | P2 | GraphQL and WebSocket fidelity / backend | Pending |
| PLAN-23 | P2 | Desktop lifecycle and packaging / desktop + QA | Pending |
| PLAN-24 | P2 | Explicit extension runtime / backend + maintainer | Pending |
| PLAN-25 | P2 | Migration, operations and reusable fixtures / DX + PM | Pending |

## Completed slices and remaining acceptance

| Package | Completed slice | Remaining acceptance before closing the package |
| --- | --- | --- |
| PLAN-01 | Audit maps the original stories and missing workflows to the execution queue | Assign accountable maintainers; reconcile legacy ledgers; publish a supported-capability/release manifest |
| PLAN-02 | Continuation Windows 387 and Linux 386 tests per run (Linux twice), Clippy/format and explicit Rust skip-policy regressions pass; earlier UI/SDK/image evidence retained | Observe hosted OS matrix; extend skip policy to other runners; preserve reproducible release evidence |
| PLAN-03 | Minimal native HTTP requests receive IDs; shared tagged payload/envelope fixtures and actual-route validation tests | Versioned full JSON Schema/OpenAPI contract, uniform error/casing cases, documented compatibility policy and broader route coverage |
| PLAN-04 | Tested defaults < TOML < env < explicit CLI, file selection, runtime settings, fail-fast unsupported settings; real custom-port/key CLI import/export and missing-key rejection | Operational mode metadata in health/status and supported deployment qualification. Keep unsupported TLS/UI-disable/journal-disable settings explicit |
| PLAN-05 | Production asset/API/WebSocket origin paths; deep links; tab-scoped key entry; first-message WebSocket authentication and compatible header clients | Browser-driven sign-in/reconnect/reload interaction, accessibility and packaged-platform qualification; do not imply mock request events work until PLAN-13 |
| PLAN-06 | Rebuilt image embeds UI and PostgreSQL support; SQLite/PostgreSQL smoke, health/non-root, eight-store persistence and reset probes pass; wrappers bind admin correctly | Intended host-port exposure; all four actual wrappers must start, become ready and create/call/delete a stub; wider platform qualification |
| PLAN-07 | Java/Node/Python/Go payload translation and native round trips; authenticated custom-port service workflow passed in all four | Complete update, negative schema/error/auth, reset and envelope matrix; minimum toolchain versions; wrapper lifecycle and distribution qualification |
| PLAN-08 | Parameterized paths route through templates; UI import count uses actual casing; required/optional scalar query/header constraints are enforced; invalid parameter imports preserve existing storage/router | New strict-import and batch rollback regressions require execution; full schema/serialization/regex fidelity remains PLAN-18; crash/cancellation and concurrent mutation ordering remain open |
| PLAN-09 | Contract cleanup retained; single-server admission gate drains admitted requests, SQL reset is transactional, recording and old streaming sessions are invalidated, scenario definitions return to Started; deterministic memory/SQLite/PostgreSQL rollback, concurrency and reopen regressions | Execute new packaged memory/SQLite/PostgreSQL acknowledged-reset force-restart matrix and strengthened rollback/session assertions; arbitrary external writers/multi-instance coordination (PLAN-15); pre-commit process-kill/indeterminate-commit recovery |
| PLAN-10 | Empty repeating SSE rejected; empty legacy stream safe; zero-delay repeats yield | Cancellation/slow-consumer tests and explicit limits for body, events, connections and journal across protocols |
| PLAN-11 | Root quickstart, supported configuration and unsupported-capability guidance | Resolve license/package identity, add agreed contribution/security/support guidance and execute final package quickstart |
| PLAN-15 | PostgreSQL migration correction; eight-store restart/replacement persistence on both backends; immediate reset on both and post-reset replacement readback on PostgreSQL | Broader backend parity/failure recovery; atomic scenarios; synchronized multi-instance routing or explicit single-instance scope |
| PLAN-19 | Shared-affix optimization preserves exact byte-level edit distance and normalization; independent full-matrix oracle and large-input regressions; absent-value logical combinators now have truth-table coverage | Unsupported matchers/responses, representative compatibility matrix and general resource bounds |

The completed PLAN-07 slice passed Python 25 tests, Node 2, all Go tests including service conformance, and Java 3, without skips in that service run. It does not prove every SDK feature or Testcontainers lifecycle. The PLAN-04 slice is complete only for the settings explicitly declared supported.

## Current qualification status

| Gate | Status |
| --- | --- |
| Windows default Rust workspace | Continuation: 387 passed, 0 failed, 0 ignored; `target/backlog-validation-recovery-windows/workspace-tests-final.log` |
| Linux all-feature workspace | Continuation: two runs each 386 passed, 0 failed, 1 allowed opt-in PG ignore; `target/backlog-validation-recovery-linux/attempt-3/results.json` |
| PostgreSQL migration service test | Passed: 1; `target/backlog-validation-postgres/service-regression.log` |
| UI build/integration | Passed twice: 6 tests each; `target/backlog-validation-ui/results.json` |
| Four SDK service suites | Passed; `target/backlog-validation-clients/results.json` |
| Earlier Windows binary auth/import/export/restart/reset | Runner-qualified pre-contract-fix binary passed two cycles; `C:/workspace/mockpilot-toolcache/windows-smoke-qualified.log`; owned PID/exit evidence under `target/backlog-validation/smoke/1798319974265070600/` |
| Smoke runner lifecycle regressions | Five tests passed twice; mandatory CI gate; `target/backlog-validation-smoke-lifecycle/results.json` |
| Final Linux Clippy and Rust formatting | Continuation passed; `target/backlog-validation-recovery-linux/final-lint.log` |
| Final packaged PostgreSQL qualification | Passed smoke twice, health/non-root, eight-store persistence/replay, confirmed reset, post-reset app-replacement durability and cleanup; `target/backlog-validation-postgres-reset/` |
| Final packaged SQLite qualification | Passed smoke twice, health/non-root/writable volume, eight-store restart/replacement persistence, immediate confirmed reset and cleanup; `target/backlog-validation-sqlite-image/results.json` |
| Confirmed reset contract cleanup | Specific defect closed: three route regressions pass in final Windows/Linux workspaces and rebuilt SQLite/PostgreSQL image reset probes pass; PLAN-09 remains partial |
| Windows all-feature qualification | Blocked by Defender SQLx macro DLL rejection; protection remains enabled; Linux qualification is separate |
| Host-published Podman connectivity | Blocked by local netavark networking error; namespace tests cannot close this criterion |
| Hosted CI | Authored; no hosted pass included in this local evidence snapshot. Check the exact remote commit |
| Source destination | Authorized initial publication to `mockagents/mockpilot`, with `main` and the implementation branch at the same snapshot; no release/package/image publication |
| SDK dependency advisories | 10 npm advisories pending triage and remediation/disposition |

Gate receipts retain their recorded source revisions and working-tree inventories. Final gate status and image identity are in `target/backlog-validation-reset-linux/final-gates.json`, with source hashes in `qualified-working-tree.json`. The tested reset correction and build support are committed as `e6af655` and `512f62a`; `committed-source-verification.json` confirms all six implementation files match the qualified source hashes. Image qualification applies only to the recorded identity and scoped checks; hosted CI remains unobserved.

The initial Windows smoke qualification attempt exceeded its 15-second CLI process deadline and then hit a locked-log cleanup error. The corrected runner stores evidence outside temporary database folders, preserves original failures, tracks/stops owned children and allows bounded 45-second CLI startup with a 5-second HTTP timeout. Five regressions passed twice and the binary rerun passed two cycles without removing assertions. The final qualified image for both backends is `b3ef8e7c083802515f3cc057a005fb163fc9c9fa4605a8947edca8350afaa878`. PostgreSQL retained separate database storage across app/local-volume replacement and preserved the post-reset snapshot across a second replacement. SQLite image restart/replacement persistence was checked before reset; its immediate reset passed, and durable contract deletion is separately covered by the SQLite route/reopen regression.

The SQLite image reset probe exposed retained contracts. Contract deletion and its route regressions are now committed and qualified by final full-suite and rebuilt-image gates on both backends. Scenario definitions intentionally remain and return to `Started`. This earlier image qualification closes the specific contract-retention defect. It did not qualify atomic session isolation or recording reset. Earlier-image failure evidence remains preserved; the newer source-only qualification is recorded separately below.

## Loop contract

1. Select the next dependency-ready item and reproduce its failure with a focused test.
2. Implement the smallest complete behavior; preserve unrelated work and compatible clients.
3. Run focused tests, then the relevant integration/build gates. Investigate failures; never convert an unexpected failure into a skip.
4. Repeat the disposable lifecycle checks after correcting a state/concurrency defect.
5. Review the diff, commit the tested increment, and record exact evidence plus remaining criteria.
6. Continue with the next ready item. A local commit is not a release or proof that hosted CI passed.

Use `scripts/validate_backlog.py --repeat 2` for repeatable local gates and `scripts/smoke_backlog.py` for the packaged runtime. Both stop on failure. The loop requires an active execution session; no background scheduler or automatic publication is configured.

### PLAN-09 isolated qualification (2026-12-27)

See [PLAN-09 Reset Isolation Qualification](reviews/PLAN09_RESET_ISOLATION_2026-12-27.md) for the exact baseline, deterministic tests, commands, observed results and limitations. The source-level gate covers one server sharing a single Storage instance. Persistent reset uses one transaction per backend; memory stores are infallible in normal use. Request admission, client cancellation, recording deduplication/redaction and pre-reset mock WebSocket/SSE sessions are covered. This does not transfer prior image qualification to the new source.

Follow-up at main `3ca159b9a20e8529285f294b72e5b29cb205b95a`: PR #4 is already merged as `4159964761b3d2bf581f83226e9af9eb7bb21abb`, with successful [post-merge Implementation CI](https://github.com/mockagents/mockpilot/actions/runs/52176188768); [current-main Implementation CI](https://github.com/mockagents/mockpilot/actions/runs/52193120061) also passed the three Rust platforms, dedicated PostgreSQL tests and packaged SQLite immediate reset. The follow-up adds recording/session rollback assertions and an owned packaged matrix which force-kills the app **after** an acknowledged, verified reset, then checks the exact durable snapshot and absence of old HTTP/SSE routes (memory must start entirely empty). The verifier and fake Docker orchestration tests pass 17/17 twice; existing runner 10/10 and lifecycle 5/5 pass twice. Rust and actual new Docker matrix were not executable in this continuation. See [follow-up qualification](reviews/PLAN09_RESET_RESTART_FOLLOWUP_2026-12-27.md). Do not close PLAN-09 or infer crash-during-commit qualification from these results.

December 28 publication continuation: applied the verified patch cleanly to main `d0eeb2e06774d521de4137ade5ac9952a02952fa` (README/screenshots only since the patch base). [Baseline CI 52222790254](https://github.com/mockagents/mockpilot/actions/runs/52222790254) succeeded; the local verifier, policy and lifecycle checks again passed 32/32 per iteration, twice. The new branch's actual Rust and three-backend restart qualification remains pending.

## Remaining release boundaries

Packaged/platform reset qualification, multi-instance isolation and indeterminate-commit recovery, request verification, event publication from mock traffic, advanced matchers, complete protocol support, desktop, plugins, licensing consolidation and release publication remain open. See the review for per-package dependencies and acceptance criteria and `reviews/PRODUCT_BACKLOG_AUDIT_2026-12-26.csv` for all 20 original stories.
