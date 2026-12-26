# MockPilot product review and backlog completion plan

Review date: 2026-12-26 (America/Chicago)  
Decision requested: none. This is the review and detailed completion plan requested for this pass.

## Product assessment

MockPilot has a substantial Rust implementation and useful foundations for a service virtualization product: HTTP matching, templates, three storage implementations, scenarios, recording, a request journal, OpenAPI generation, an admin API, and a React interface. Its strongest potential is a local-first, self-hosted mock server that makes integration tests easy to create, inspect, and reproduce across languages.

The implementation is **an integrated prototype that needs completion and qualification**, rather than a feature-complete replacement for established mock servers. The main problem is the gap between individual components and complete user workflows. Examples include an embedded UI that assumes a development proxy, SDKs whose payloads do not match the server, storage configuration that never reaches startup, and an OpenAPI importer that generates literal paths for parameterized endpoints. Several advanced capabilities are models or scaffolding rather than working runtime features.

The next milestone should be a **qualified developer preview**: install, create a mock, call it, verify the request, diagnose a mismatch, save/reload, and repeat a test reliably. Complete this loop before expanding protocol breadth or presenting desktop/plugins as finished.

Mockito is principally an in-process Java mocking framework; MockPilot addresses network service dependencies and should complement it. WireMock and MockServer are the closer service-mocking comparisons. Current official documentation already describes verification, rich matching, and broader integration capabilities; the existing comparison table needs correction rather than stronger superiority claims. Sources: [Mockito](https://site.mockito.org/), [WireMock verification](https://wiremock.org/docs/verifying/), [WireMock matching](https://wiremock.org/docs/request-matching/), [MockServer OpenAPI](https://www.mock-server.com/mock_server/using_openapi.html), checked 2026-12-26. These sources establish category expectations, not a benchmark or an exhaustive edition-by-edition comparison.

## Baseline and review limits

| Item | Observed baseline |
| --- | --- |
| Checkout | `C:\Users\anand\Downloads\Projects\mockpilot` |
| Origin | `https://github.com/anandtopu/mockpilot.git` |
| Branch | `fix/review-reset-compat` |
| HEAD | `2118fb1c570c053e02fdd4f8f9b94538ece0401d` |
| GitHub baseline | Open PR #11 base SHA matches local HEAD; repository metadata reports private visibility |
| Existing work | Uncommitted changes in admin errors/reset/validation, matcher and response validation, docs, four clients, and UI reset handling; preserved |
| Review coverage | Eight workspace crates; desktop source; React routes/client; four Testcontainers modules; Docker; docs; ignored local planning files; local and remote review ledgers |
| Evidence type | Source inspection plus the targeted checks listed below. Source-confirmed defects are distinguished from interoperability or release claims still needing execution |
| Changes made in this pass | New review/planning documents only; no implementation, commits, issue publication, deployment, or merges |

File-and-line references below refer to the reviewed working tree. The uncommitted changes are part of that snapshot, not evidence that a fix has shipped. No existing application database was opened or modified for this review.

### Why the existing backlog cannot be used as a completion score

- `local_docs/BACKLOG.md` calls most capabilities complete and says the four Testcontainers libraries have not started. All four client directories exist. `local_docs/PROGRESS.md` says they are complete.
- The same files contain historical test totals of 150 and 326. Neither is a current qualification result.
- `local_docs/` is ignored by Git (`.gitignore:1–3`), so the purported source of truth is unavailable to a fresh contributor checkout.
- The tracked `reviews/CONSOLIDATED_REVIEW.md` is a June review. [PR #11](https://github.com/anandtopu/mockpilot/pull/11) has a July description claiming 126 open items, while its actual September file at `29cb70037cf49bf5324933e8a0770fd85017cf2a` claims 162 open, 96 resolved, and two won't-fix entries. These are reported ledger counts, not independently validated totals.
- IDs have changed meaning: the merged commit calls MP-009 reset confirmation and MP-010 validation; the remote ledger uses those IDs for SQLite foreign keys and WAL checkpointing. Duplicate findings and separate test-gap entries further inflate counts.

Do not bulk implement or close items from those counts. Use the story audit accompanying this report and the stable `PLAN-xx` work packages below. Retain legacy IDs as source-qualified aliases, including title, document revision, and evidence. Reconcile a finding before assigning severity or writing its regression test.

## Feature readiness inventory

“Implemented foundation” means substantial code exists; it does not imply release qualification. “Partial” means at least one important user-visible requirement is missing. “Scaffold” means a model/interface exists without the promised end-to-end capability.

| Capability | Assessment | Main completion gap |
| --- | --- | --- |
| HTTP serving and basic matching | Implemented foundation | Need packaged end-to-end tests, consistent verification, validation, and concurrency behavior |
| Advanced matching | Partial | XML/XPath, date and JSON Schema variants are not implemented |
| Response templating | Implemented foundation | Cross-protocol consistency and deterministic generated data need qualification |
| Response faults/files/proxy/delays | Partial | File bodies, faults, per-stub proxy, lognormal and chunked-dribble delays are explicitly unsupported |
| Admin API | Partial | Shared schema, errors, capabilities, validation, pagination and client compatibility |
| CLI | Partial | Config loading, admin URL/key, storage selection, verification and contract commands |
| Memory storage | Implemented foundation | Same behavioral contract and reset guarantees as durable backends |
| SQLite | Implemented foundation | Reset consistency, error propagation, restart and concurrent-update evidence |
| PostgreSQL | Partial | Deployment configuration, compiled feature, migrations and service-backed parity tests |
| Journal | Partial | Specialized protocols bypass common journaling; request-pattern verification is absent |
| Near-miss analysis | Implemented API foundation | UI explanations, correct filters and scale qualification |
| Stateful scenarios | Partial | Concurrent transitions, namespaces, persistence evidence and missing scenario UI |
| Recording | Partial | Session isolation, query-aware deduplication, replay fidelity, redaction and review workflow |
| Contract validation | Partial | Matching differs from actual serving; non-JSON/missing bodies can evade comparison |
| OpenAPI import | Partial | Parameterized paths are wrong; schema fidelity, preview and 3.1 conformance need work |
| Admin WebSocket events | Partial | Mock request handler is not connected to the admin event bus |
| WebSocket mocking | Partial | Real client tests, binary fidelity, bounded resources and lifecycle behavior |
| SSE mocking | Partial | Empty repeating stream panics; pacing/resource/lifecycle tests missing |
| gRPC | Scaffold for native gRPC | Current JSON approximation lacks protobuf framing, descriptors and proper trailers |
| GraphQL | Partial | Simplified parsing; response options, schema/introspection and protocol validation incomplete |
| Plugin system | Scaffold | Manifest discovery/registry exists; runtime loading and invocation are not integrated |
| React UI | Partial | Embedded deployment broken; only five pages; missing scenario, recording and contract workflows |
| Desktop | Scaffold/partial | Manifest fails Cargo metadata; stop/project switch do not control the running server correctly |
| Java/Node/Python/Go integrations | Partial | Payload mismatches, container readiness and real-server qualification; not “not started” |
| Docker distribution | Partial | UI build absent, storage/feature mismatch, and container network setup gaps |
| Documentation | Substantial but inaccurate | Claims exceed implementation; install/migration examples require executable validation |
| OSS onboarding | Missing foundation | No tracked root README, LICENSE, CONTRIBUTING, SECURITY or release workflow; license metadata differs |
| CI/release qualification | Missing foundation | Only documentation workflow is tracked; no code, SDK, image or desktop release gates |

## Confirmed gaps and their product impact

### 1. First-run installation and embedded UI are not a complete workflow

The UI client prefixes calls with `/api` (`ui/src/api/client.ts:3–9`), which only the Vite development proxy rewrites (`ui/vite.config.ts:13–18`). The server exposes `/stubs`, `/journal`, etc., rather than `/api/...` (`crates/mockpilot-admin/src/routes.rs:79–192`). Vite has no deployment base, and `BrowserRouter` has no basename (`ui/src/main.tsx:9`). The production build emits `/assets/...`; the embedded server serves assets beneath `/__admin/ui/`.

`docker/Dockerfile:1–5` builds Rust without building the UI. `crates/mockpilot-admin/build.rs` permits an empty asset directory, and `handlers/ui.rs:49–77` then serves a 503 placeholder. A successful Rust build therefore does not demonstrate a usable packaged UI.

**Impact:** the advertised free UI can fail on the exact installed/container workflow new users try first. Fix asset base, routing, API origin and image assembly together; a development-server screenshot is insufficient evidence.

### 2. Configuration promises do not reach the process that serves requests

`crates/mockpilot-cli/src/commands/start.rs:22–30` constructs default configuration and overrides network/auth values only. No TOML loader or storage/journal/UI environment loader is wired into that path. The standalone server binary uses fixed ports (`crates/mockpilot-server/src/main.rs:10`). TLS, `journal.enabled`, and `ui.enabled` are represented in config but not honored by the server; serving uses plain `axum::serve` (`server.rs:183–185`).

The PostgreSQL Compose file sets storage environment variables, but the CLI currently ignores those storage values, leaving the default SQLite configuration. Separately, if `StorageBackend::Postgres` reaches a build without the feature, `server.rs:80–83` falls back to memory. The Docker build does not enable that feature. These are distinct defects; this review did not execute Compose or claim its actual runtime backend was observed.

**Impact:** users cannot trust backend selection, database path or configuration files. Unsupported durable storage must fail startup visibly. A health endpoint should identify the actual backend and readiness without revealing credentials.

### 3. SDKs compile against a different payload contract

Node and Go types and the Java builder use WireMock-like fields such as `urlPath` and plain response bodies; the server uses tagged URL/body forms and nested scenario data. Evidence: `testcontainers/node/src/types.ts:15–35`, `testcontainers/go/client.go:25–42`, Java `StubMapping.java:139–151`, and server `stub_mapping.rs` / `request_matcher.rs`.

All four clients send bare lists for batch operations and raw OpenAPI content where the server expects envelopes. For example, Node `MockPilotContainer.ts:165–171,216–221` conflicts with `handlers/stubs.rs:194–201` and `handlers/openapi.rs:10–24`. The UI expects `stubsCreated`, while the backend currently serializes `stubs_created` (`client.ts:89–90`, `openapi.rs:17–20`).

All four container constructors omit the admin bind override needed to reach a listener that defaults to loopback inside the container. Unit tests using a mocked HTTP server do not establish compatibility with MockPilot.

The first HTTP example has another contract problem: `StubMapping.id` is required during deserialization (`core/src/stub/stub_mapping.rs:15`), while documentation omits it. The handler generates an ID only after successful deserialization. A dedicated create-request model should allow the documented minimal payload and let the server assign identifiers. Several Testcontainers documentation examples also call methods that do not exist in the current clients.

**Impact:** an integration library can pass its own tests while failing to create a useful mock. Define one versioned admin contract and exercise every client against the same built image.

### 4. OpenAPI import does not reliably produce callable endpoints

`crates/mockpilot-openapi/src/generator.rs:88–95` creates `UrlPattern::UrlPath(path)` even for `/users/{id}`. `request_matcher.rs:88–94` performs literal matching for that variant, so `/users/42` does not match that generated stub. The existing generator test checks the generated variant rather than making the request (`generator.rs:599–602`).

Generation covers a subset of methods/media/schema forms. Arrays and numeric examples are not fully constrained by schema requirements (`generator.rs:210–211,271–285`). The parser uses `openapiv3::OpenAPI` (`parser.rs:1,9–16`); full OpenAPI 3.1 semantics are not established by the current tests. Recursion is depth-limited (`generator.rs:169–171`), so an unbounded-recursion claim would be incorrect; truncating to null can still violate the schema.

**Impact:** spec import may appear successful but generate mocks that do not serve real client requests. Require actual requests and schema-valid generated examples before claiming compatibility.

### 5. “Live” request inspection can remain stale

The broadcast sender is created in `build_admin_app` (`server.rs:288–300`) and is absent from the mock `AppState` (`crates/mockpilot-protocol/src/http/handler.rs:20–29`). There are no mock-handler sends of `stub_matched` / `stub_unmatched`. Dashboard code waits for those events and stops polling when its WebSocket connects (`Dashboard.tsx:39–61,103–123`).

SSE, gRPC and GraphQL return early before the HTTP journal path (`http/handler.rs:43–129`); WebSocket uses separate journal writes without the same pruning policy (`websocket/handler.rs:95,164,188`).

**Impact:** connection status can look healthy while activity is missing. Use one event/journal lifecycle contract across supported protocols, with explicit streaming event semantics and resynchronization after reconnect/lag.

### 6. Request verification and failure diagnosis are incomplete

`handlers/journal.rs:13–17,89–99` accepts pagination and returns a global count. It does not expose request-pattern verification with exact/at-least/at-most/never assertions. The near-miss API is useful but has no corresponding inspector workflow in the UI.

**Impact:** users can define responses without a reliable way to assert the expected interaction happened. Add verification using the same matcher as serving, including time windows, isolation scope, useful mismatch output, and a nonzero CLI exit status on failed assertions.

### 7. Reset and recording do not yet guarantee repeatable tests

`handlers/system.rs:77–107` promises to clear contracts but does not call the contract store; `ContractStore` lacks `clear` (`storage/src/traits.rs:76–80`). Reset does not stop recording or reset its processor. Sequential storage clears can fail before router synchronization.

Recording start clears session header additions but not deduplication history (`handlers/recording.rs:112–128`). The signature is based on method/path/body rather than query-aware identity (`core/src/recording/mod.rs`, `compute_signature`). Stored mocks and journals need separate redaction rules. Network destination policy needs validation at connection and redirect time, plus an explicit configuration for intentionally recording authorized local development services.

**Impact:** a second test or recording session can behave differently from the first. Qualify repeated start/record/stop/reset cycles, late in-flight requests, failed storage writes, and restart persistence with synthetic services.

There is a related serving race to reproduce: after serving, the handler writes back an entire earlier stub to update its hit count (`http/handler.rs:335–337`). Store updates can upsert that old definition (`storage/memory.rs:57–59`, `sqlite.rs:378–380`, `postgres.rs:230–232`), risking lost edits or resurrection after deletion. Scenario matching and transition are also separate operations (`http/handler.rs:169,324–331`). Use atomic metadata updates and conditional state transitions; validate concurrent hits, edits, deletes and scenario changes under controlled scheduling. These race outcomes are source-derived risks, not runtime reproductions from this review.

### 8. Advanced features are overclaimed or only partially wired

- `matching/pattern.rs:82–95,274–275` explicitly identifies unimplemented XML/XPath/date/JSON Schema patterns.
- Its early absent-value handling (`pattern.rs:118–123`) precedes logical combinators; add truth-table cases for `Or([Absent, ...])` and `Not(Present)` so implemented combinators obey their expected semantics.
- `stub/stub_mapping.rs:117–136` identifies unsupported file bodies, faults, per-stub proxy and two delay modes. New unsupported HTTP definitions are rejected; existing uncommitted work improves error reporting and permits legacy edits. This is compatibility handling, not completion of those features.
- `protocol/src/grpc/mod.rs` implements JSON approximation rather than native protobuf gRPC. Native unary/streaming and proto/reflection requirements in the original backlog remain open.
- GraphQL response construction ignores several response-definition options and returns template text without rendering (`protocol/src/graphql/mod.rs:227–243`).
- Plugin loading currently reads manifests; `/plugins/reload` rescans and reports a count (`plugin/src/loader.rs:7–30`, `admin/src/handlers/plugins.rs:35–44`). The request pipeline has no plugin execution path.

**Impact:** feature labels encourage users to design tests around unsupported behavior. Publish a capability matrix and return actionable errors for unsupported options. Complete functionality in separate qualified increments.

### 9. Streaming, contracts and desktop need correctness work

SSE resets its index to zero then indexes the event list when `repeat=true`, even if the list is empty (`protocol/src/sse/handler.rs:57–65`). Creation does not reject the empty repeating configuration (`admin/src/handlers/sse_stubs.rs:29–42`). This is a source-confirmed handler-task panic path, not a claim that the entire server process was observed to crash.

Contract validation selects a stub using method/path instead of the full serving matcher and only compares bodies when both decode as JSON (`core/src/contract/mod.rs:149–153,187–239`). Missing/non-JSON bodies and different request variants can therefore yield misleading results. Distinguish recorded-example drift from schema or consumer-driven contract verification.

Desktop metadata fails because the package believes it belongs to the root workspace but is not a member/excluded package. Stop only changes a flag; project switch changes metadata without restarting the correct database (`tauri/src/commands.rs:63–69,134–151`). Startup uses default config instead of the project DB path (`commands.rs:36–38`). Icons referenced by the bundle are absent.

**Impact:** these capabilities must remain experimental until real-client and lifecycle tests prove the promised behavior.

### 10. Contributor and release readiness are missing

Only `.github/workflows/docs.yml` is tracked. There are no tracked code-test, client-conformance, image or release workflows. Root README/LICENSE/CONTRIBUTING/SECURITY files are absent from the tracked inventory. Rust declares Apache-2.0 while Node/Python metadata declares MIT. Repository URLs also differ between metadata and actual origin.

**Impact:** contributors cannot reproduce the advertised product, and releases lack evidence that the documented workflows work. Establish a public-facing project identity and licensing decision, then add accurate onboarding, support boundaries, and release automation. Private visibility is an observation, not a recommendation to change visibility automatically.

Operational hygiene also needs attention: `server.rs:71` logs the full PostgreSQL URL, which may include credentials. Sanitize connection details and validate redaction in startup/error logs. Generated Python bytecode and package metadata are tracked; remove these in a separate repository-hygiene change and add appropriate ignore rules.

## Prioritized execution backlog

P0 blocks an honest, usable developer preview. P1 completes the core testing workflow. P2 completes broader original promises or adds improvements after the core is qualified. Effort is a rough engineering estimate: S = 1–3 days, M = 4–7 days, L = 1–2 weeks, XL = 3–6+ weeks. These are initial sizing ranges, not delivery commitments. Owners are role recommendations, not assignments to named people.

| ID | Priority | Deliverable / owner | Size | Dependencies | Acceptance evidence |
| --- | --- | --- | --- | --- | --- |
| PLAN-01 | P0 | Canonical backlog and capability manifest / PM + maintainer | S | None | Every original story has an audited status, owner role, test evidence and release scope; legacy IDs mapped by source/title; no unsupported feature marked complete |
| PLAN-02 | P0 | Reproducible CI baseline / build + QA | M | 01 | Locked Rust checks/tests on supported OSs; UI build; client unit tests; service-backed tests produce artifacts; unexpected skips fail |
| PLAN-03 | P0 | Versioned admin schema and common fixtures / backend + DX | M | 01 | JSON schema/OpenAPI contract for tagged payloads, envelopes, casing and errors; server-generated IDs on minimal create requests; backward-compatibility policy; fixture round trips on actual routes |
| PLAN-04 | P0 | Runtime configuration and honest startup / backend | M | 01,02 | Defaults < TOML < env < CLI precedence tested; ports/backend/path honored; import/export accepts admin URL/key; unsupported backend/TLS config errors; health/logs report actual mode without secrets |
| PLAN-05 | P0 | Packaged UI, auth and custom ports / frontend + backend | M | 02,03 | Built binary loads assets, routes and API from embedded origin; reload deep links; API-key workflow and authenticated event stream; works on nondefault ports |
| PLAN-06 | P0 | Docker and Testcontainers connectivity / build + DX | M | 02,04,05 | Image contains built UI; PostgreSQL feature included when offered; admin reachable only through intended mapping; four wrappers become ready and create/call/delete a stub |
| PLAN-07 | P0 | Four-client API conformance / DX | L | 03,06 | Shared real-server suite covers create/update, batch envelopes, import, errors, reset confirmation, authentication and nondefault ports in Java/Node/Python/Go |
| PLAN-08 | P0 | OpenAPI callable-path and API-result fixes / backend + frontend | M | 02,03 | Import `/users/{id}`, call `/users/42`; query/header parameters match as specified; UI displays actual import count; malformed specs cause no partial write |
| PLAN-09 | P0 | Reset/session isolation / backend + QA | L | 02,03 | Define reset scope; contracts/protocol stubs/scenario state/journal/recording handled consistently; repeated cycles and concurrent in-flight completion cannot resurrect cleared state; failure is recoverable and visible |
| PLAN-10 | P0 | Streaming validation and resource bounds / backend | M | 02 | Empty repeating SSE rejected; legacy empty stream ends safely; zero-delay repeat yields fairly; cancellation closes streams; bounded body/event/connection behavior tested |
| PLAN-11 | P0 | OSS onboarding and claim correction / maintainer + PM | M | 01,04,05,06 | Root README and chosen license text; consistent package identity/license; contribution/security/support docs; executable quickstart; unsupported capabilities explicitly labeled |
| PLAN-12 | P1 | Request verification and scoped journal / backend + DX | L | 03,09 | Full request-pattern count and exact/min/max/never verification; same semantics as matching; isolation/time windows; errors explain mismatches; CLI/client failure assertions |
| PLAN-13 | P1 | Reliable live inspection / backend + frontend | L | 03,05,09 | Mock-side match/miss events reach UI; supported protocol journal parity; reconnect/lag triggers resync; no duplicate counts; near-miss request/response comparison available |
| PLAN-14 | P1 | Safe, reproducible recording / backend + frontend | L | 03,09,10 | Query-aware configurable identity, fresh session dedup, repeated responses preserved by policy, header/body/query redaction, bounded forwarding, destination policy and stop/review/accept UX |
| PLAN-15 | P1 | Storage and concurrency guarantees / backend + QA | L | 04,09 | Memory/SQLite/PostgreSQL pass common suites; durable restart; transactional migrations/reset where supported; atomic hit counters and conditional scenario transitions; delayed requests cannot overwrite/delete-resurrect stubs; document single-instance limits |
| PLAN-16 | P1 | Trustworthy contract workflow / backend + frontend | L | 03,12,15 | Validation resolves same stub as runtime; missing/text/binary/JSON changes detected; results distinguish drift from schema validation; saved reports and CLI exit status; contract UI |
| PLAN-17 | P1 | Scenario and authoring UX / frontend + backend | L | 05,12,13,15 | Scenario inspect/create/reset plus state visualization; advanced request fields editable without lossy round trip; journal filter/near-miss panel; protocol CRUD entry points; keyboard/error/empty-state tests |
| PLAN-18 | P1 | OpenAPI conformance and deterministic data / backend | L | 08,15 | Version/dialect support stated; examples/defaults/constraints respected; seeded generation; preview before import; stable re-import policy; 3.0/3.1 composition/reference fixtures and schema validation |
| PLAN-19 | P1 | Qualified matching/response parity / backend | XL | 02,03,10,15 | Qualify existing fixed/uniform delays including invalid ranges and absent-value combinators; implement JSON Schema first, then XML/XPath/date matchers, file bodies, lognormal/chunked delays, faults and per-stub proxy; conformance tests for each; preserve explicit unsupported errors until done |
| PLAN-20 | P1 | Repeatable releases and measurements / build + QA | L | 06–11,12–19 as scoped | Versioned binaries/image/client packages; fresh-machine install tests; restart and repeated-lifecycle qualification; SBOM/checksums; measured latency/startup/memory reports with hardware and workload |
| PLAN-21 | P2 | Native gRPC / protocol specialist | XL | 03,10,12,15,20 | Descriptor/proto import, native unary first, trailers/deadlines/errors tested with generated clients; server streaming next; explicit unsupported streaming modes; reflection only when tested |
| PLAN-22 | P2 | GraphQL and WebSocket fidelity / backend | L–XL | 10,12,13,19 | AST-based operation selection, documented schema/introspection support and response-option semantics; real WS binary/order/close/reconnect tests; unsupported options rejected |
| PLAN-23 | P2 | Desktop lifecycle and packaging / desktop + QA | XL | 04,05,09,20 | Workspace/build fixed; start/stop manages task and listener lifetime; project uses its own DB; switching stops/restarts safely; icons; Windows/macOS/Linux install and lifecycle smoke tests |
| PLAN-24 | P2 | Explicit extension runtime / backend + maintainer | XL | 03,10,19,20 | Select supported extension model; versioned host contract; real load/invoke/unload test; permission/resource model enforced or clearly documented; reload changes behavior, not just manifest count |
| PLAN-25 | P2 | Migration, operations and reusable fixtures / DX + PM | L–XL | 12,18,19,20 | WireMock/MockServer conversion reports unsupported fields; portable project bundles; structured diagnostics/metrics; curated versioned fixtures and optional TestLookup/MockAgents examples after core qualification |

Do not convert the old review ledger directly into another 162 tickets. For each accepted finding, link it to the applicable work package and add its specific regression case. Test-only duplicates belong to the parent behavior, not independent product features. New security engineering should use established libraries and defensive interoperability checks; no attack development is required to complete this plan.

## Completion criteria for the missing user workflows

| User job | Required end-to-end behavior | Main work packages |
| --- | --- | --- |
| Create my first mock | One documented install command; create via UI/CLI/client; application receives correct response; invalid input has actionable feedback | 03–08,11 |
| Prove my application called the dependency | Verify request matcher/count; test isolation; readable mismatch; nonzero failed assertion | 09,12,13 |
| Debug a failure | Request and response inspector, near misses, live updates, connection/error state and copyable reproduction | 05,12,13,17 |
| Create mocks from a specification | Preview; path parameters work; schema-valid examples; warnings on unsupported constructs; reproducible re-import | 08,18 |
| Record and share a workflow | Explicit target; redaction preview; capture/stop/review/accept; deterministic playback; export/import; second recording starts clean | 09,14,25 |
| Test a stateful flow | Inspect current state and legal transitions; isolated namespace/test run; atomic transitions; reset; persistent restart when configured | 09,15,17 |
| Check drift in CI | Correct interaction selected; schema/example modes explicit; persisted report, machine-readable output and failing exit code | 12,16 |
| Use a language SDK | Start container; authenticated API access; shared canonical payload; same behavior across four languages | 03,06,07 |
| Use the desktop app | Install; start; stop releases ports; switch project actually changes data store; no data loss; restart restores selected project | 23 |
| Extend the product | Discover documented extension point; execute a sample extension; observe errors/resources; unload without restart if promised | 24 |

## Delivery sequence and release boundaries

The sequence below is deliberately based on dependencies rather than feature count. Calendar ranges assume two full-time engineers (backend and full-stack/DX) plus shared QA/maintainer time. Parallel work is possible, but these ranges must be re-estimated after the first milestone. Completing native gRPC, desktop and an extension runtime will require additional specialist capacity or a later release.

| Milestone | Indicative window | Scope | Exit gate |
| --- | --- | --- | --- |
| M0: reliable baseline | Week 1 | 01–03; adjudicate existing local edits | Canonical backlog, current tests and schema fixtures; no reliance on stale totals |
| M1: usable preview | Weeks 2–4 | 04–11, with 15 persistence checks needed for offered backends | Fresh install + embedded UI + four clients work; no silent storage fallback; repeatable reset; no known P0 in included capabilities |
| M2: useful testing platform | Weeks 5–8 | 12–18 | Verify/debug/record/scenario/contract workflows work against disposable services; documentation scenarios execute in CI |
| M3: qualified core release | Weeks 9–12+ | Prioritized portions of 19, plus 20 | Published support matrix backed by release-candidate evidence; reproducible artifacts and measured performance |
| M4: complete extended promises | Separately sized; likely another 8–16+ calendar weeks with parallel specialists | Remaining 19 and 21–25 | Native-client protocol qualification, desktop lifecycle packages, real extension runtime and migration evidence |

P2 work is **explicitly pending**, not removed or marked done. The product can release a narrower qualified core while these items remain experimental. Do not use the M1 or M3 date as a promise to finish the entire historical backlog.

### First implementation PR sequence

1. Preserve and independently qualify the existing reset/error/compatibility changes; record their exact diff and tests. Do not mix them into new feature PRs without understanding their intent.
2. Add the canonical backlog/capability matrix and reproducible CI. Include the failing real-server client examples as regression tests.
3. Standardize admin payload fixtures and error/capability contracts; make the smallest compatibility-preserving changes needed.
4. Wire configuration with explicit precedence and fail-fast backend selection; add fresh-process tests.
5. Fix embedded UI routing/assets/auth/custom ports and build it into the image; add a packaged browser smoke test.
6. Fix all four clients and container readiness against that image; use the shared fixtures rather than independent mocked schemas.
7. Fix parameterized OpenAPI imports, reset/session isolation and SSE validation in separate focused PRs.
8. Qualify the developer preview twice from clean disposable state, then start the verification and inspection workflows.

Each PR should carry the relevant PLAN ID, original-story aliases, an observable before/after example, regression evidence, documentation changes and any compatibility impact. A feature is complete only after its user workflow and packaged distribution pass, not when a handler or struct exists.

## Product improvements beyond defect completion

1. **Make deterministic tests the central value.** Seed fake data and delays, support explicit test scopes, document reset semantics and provide portable fixtures. This helps QA and platform teams trust failures.
2. **Explain mismatches clearly.** Show expected versus received fields, the chosen stub and its priority, scenario state, and the closest alternatives. Offer a controlled “create stub from request” action with redaction.
3. **Design for local use first.** Provide one clear local binary/container path, offline-friendly examples, and no required account. Keep shared-host auth, network exposure and recording-target policy explicit.
4. **Make compatibility measurable.** Publish supported protocol/matcher/import features with examples and versions. Advertise native gRPC only after native clients pass; distinguish GraphQL request matching from a complete GraphQL server.
5. **Reduce contributor setup time.** Root README, architecture overview, one test entry point, stable issue templates, small starter tasks, and documentation generated from the API schema.
6. **Use real adoption evidence to choose extras.** Pilot with application developers, QA/SDET engineers and platform engineers. Measure setup time, failed integrations and requests for missing capabilities before prioritizing load tooling, hosted collaboration, AI features or broad multi-instance support.

Recommended success targets are targets to validate, not current measurements: a first mock and verification within five minutes from the documented install; all four client golden workflows passing; zero silently ignored advertised options; no state leakage across repeated tests; and all released capabilities supported by at least one real-client or packaged integration test. Record p50/p95 latency, memory and startup on a published workload before setting numeric performance promises.

## Qualification strategy

| Layer | Required evidence |
| --- | --- |
| Unit | Matcher truth tables, response rendering, schema validation, config precedence, error cases; no tests that merely restate an enum or mock the behavior under test |
| Route/API | Real router requests for auth, body validation, casing/envelopes, capability errors, batch atomicity and reset confirmation |
| Storage | Same contract on memory/SQLite/PostgreSQL; restart, migrations, failed-write handling, concurrency, ordering and reset behavior |
| Protocol | Real HTTP/WS/SSE clients now; generated gRPC and GraphQL clients for the capabilities later claimed; cancellation, malformed inputs and deadlines |
| SDK | Four languages against one exact built image; create/call/verify/import/batch/reset/error/auth scenarios |
| UI | Embedded production build, not just Vite; deep links, custom ports, auth, live resync, keyboard interaction, empty/error states and supported browsers |
| Distribution | Fresh Linux/macOS/Windows binary startup as offered; container architectures as published; SQLite and feature-enabled PostgreSQL images; desktop tested separately |
| Repeatability | At least two independent clean-stack runs plus repeated lifecycle/concurrency cases; retain seeds, logs and reports; document expected skips |
| Release | Exact revision and artifact versions, support matrix, changelog, package provenance/checksums, rollback/data migration notes, zero unresolved P0 for included features |

Do not widen network bindings merely to make a test green. Container listeners may need `0.0.0.0` inside an isolated container while host publishing remains loopback or otherwise controlled. Do not silently substitute memory for a requested persistent store. PostgreSQL storage alone does not establish coherent multi-instance routing; keep that deployment claim out until cache/state coordination is implemented and tested.

## Checks actually performed in this review

| Check | Result | Interpretation |
| --- | --- | --- |
| Git status, source/metadata and backlog review | Completed | Existing edits identified and preserved; no trustworthy overall completion percentage inferred |
| UI TypeScript (`tsc -p ui/tsconfig.json --noEmit --incremental false`) | Passed | Types compile; this does not prove production routing or UI behavior |
| UI Vite production build from `ui/` to a temporary directory | Passed; 1,606 modules transformed | Built HTML uses root `/assets/` paths, supporting the embedded deployment finding; Browserslist data warning present |
| Python client unit tests with external pytest plugins and bytecode/cache writes disabled | 22 passed; 5 integration tests deselected | Confirms existing isolated unit suite only; no container/server conformance claim |
| Desktop Cargo metadata | Failed | Package believes it belongs to workspace but is not configured as a member/excluded package |
| Rust workspace tests, offline | Blocked | Cached `ahash 0.8.12` unavailable |
| Rust workspace tests, normal locked invocation | Blocked before compilation | Download cache write denied under `C:\Users\anand\.cargo\registry\cache`; no fresh Rust pass count |
| Node SDK type check | Not run | Its local TypeScript dependency was not installed |
| Go tests and offline Maven validation | Inconclusive | No output during extended wait; interrupted without a pass/fail result; not classified as product failures |
| Containers/PostgreSQL/native gRPC/browser/desktop installers | Not executed | Their behavior is source-reviewed or explicitly unverified, not claimed as runtime-tested |

The build from `ui/` is the relevant frontend result. An earlier invocation from the repository root also built but produced a Tailwind discovery warning due to the invocation location; that is not counted as a product defect.

The original-story audit is supplied alongside this report as `PRODUCT_BACKLOG_AUDIT_2026-12-26.csv`. Treat that audit and this plan as a dated review baseline; update status only with linked implementation and validation evidence.
