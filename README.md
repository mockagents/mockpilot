# MockPilot

MockPilot is a Rust service-mocking server for local development and integration tests. It includes an HTTP matching engine, a request journal, response templates, durable storage, and a web interface. The project is in active development; see [BACKLOG.md](BACKLOG.md) for tested increments and remaining work.

## Build and run from source

Use Rust 1.96.0, Node.js 22, and npm. Build the UI before the Rust binary so the packaged application includes its assets.

```sh
cd ui
npm ci
npm test
cd ..
cargo build --locked --bin mockpilot
cargo run --locked --bin mockpilot -- start
```

Mock traffic uses port 8080. The admin API and UI use port 8081; open `http://127.0.0.1:8081/__admin/ui/`. The admin listener is loopback-only by default. With an API key configured, enter it in the UI connection form; the key is kept for that browser tab and is not placed in URLs.

The [monitoring guide](docs/src/monitoring.md) covers the dashboard, stub registries, request and callback inspection, near-miss diagnostics and CSV and JSON reports. The dashboard uses the latest 10,000 retained journal entries. Dedicated SSE, gRPC and GraphQL responses bypass this journal.

Create a mock using the native API format:

```sh
curl -X POST http://127.0.0.1:8081/stubs -H 'Content-Type: application/json' -d '{"request":{"method":"GET","url":{"type":"UrlPath","value":"/hello"}},"response":{"status":200,"body":{"type":"Literal","value":"Hello"}}}'
curl http://127.0.0.1:8080/hello
```

PowerShell users can use `curl.exe` or `Invoke-RestMethod` with the same JSON payload. IDs are assigned when omitted. The shared [API fixtures](fixtures/admin-contract.json) show batch and OpenAPI envelopes. This is MockPilot's native format; compatibility helpers in language clients translate their documented convenience forms.

## Configuration

Configuration resolves in this order: defaults, `mockpilot.toml` (or an explicit file), environment, explicit CLI values. See the [configuration reference](docs/src/configuration.md). Unsupported options fail rather than silently changing storage or security behavior. Native TLS termination and disabling journaling/UI are not implemented in this increment.

The default database is SQLite. PostgreSQL requires a build with `--features postgres` and an explicit connection URL; the container image includes that feature. A requested unavailable backend fails startup. Shared PostgreSQL storage does not yet imply coherent multi-instance mock routing.

A confirmed `POST /reset?confirm=true` clears HTTP, SSE, WebSocket, GraphQL and gRPC stubs, contracts and the request journal. Scenario definitions remain, with their state returned to `Started`. Use the configured admin key. Stop recording and pause test traffic before resetting; recording/session reset and concurrent isolation remain tracked work. See [reset scope](docs/src/configuration.md#reset-scope) and the [current qualification status](BACKLOG.md#current-qualification-status).

## Local containers

```sh
podman build --format docker -t localhost/mockpilot:dev -f docker/Dockerfile .
podman run --rm --name mockpilot-dev -p 127.0.0.1:8080:8080 -p 127.0.0.1:8081:8081 -v mockpilot-data:/data localhost/mockpilot:dev
```

The container binds its admin listener on its internal interfaces; these commands publish it only on host loopback. For Docker, omit Podman's `--format docker` option. Podman needs that option to retain the Docker health check. The image builds and embeds the UI. The Compose examples use loopback host mappings as well.

## Validation loop

Use Python 3.12 for the validation scripts, matching CI. Install dependencies for the checks selected, then run:

```sh
python scripts/validate_backlog.py --checks smoke-lifecycle rust ui python --repeat 2
python scripts/smoke_backlog.py --binary target/debug/mockpilot --repeat 2
```

On Windows the binary is `target/debug/mockpilot.exe`. The smoke command creates its own temporary database and ports, then checks auth, API payloads, matching, OpenAPI templates, packaged UI assets, restart persistence, and reset. `validate_backlog.py` stops on failure and records each result under `target/backlog-validation`; missing tools are failures, not silent skips. It does not commit, push, or publish.

For Java, Node, Python, and Go interoperability checks against an owned disposable server, see [testcontainers/CONFORMANCE.md](testcontainers/CONFORMANCE.md). Run clients sequentially because their fixtures reset that disposable server.

## Current support boundaries

| Area | Current scope |
| --- | --- |
| HTTP | Basic native request matching, literal/JSON/base64/template bodies, fixed/uniform delays, journal and scenarios |
| OpenAPI | Basic 3.0 generation including callable parameterized paths; complete 3.1/schema/example fidelity remains pending |
| SSE and WebSocket | Implemented handlers with focused tests; broader protocol and resource qualification remains pending |
| gRPC | JSON approximation; native protobuf interoperability is pending |
| GraphQL | Basic operation/variable matching; full parsing and introspection remain pending |
| Desktop/plugins | Experimental and incomplete; no qualified installer or executable plugin runtime claim |
| Advanced matchers/faults | Unsupported variants are explicitly rejected; see capability review |
| Verification/contracts | Basic journal and drift foundations; full assertion/contract workflows remain pending |

The [product review](reviews/PRODUCT_REVIEW_AND_DELIVERY_PLAN_2026-12-26.md) provides evidence and completion criteria. Component license metadata currently differs; licensing consolidation and distribution governance remain tracked work, and no package/release publication is implied by this source checkout.
