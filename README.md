<h1 align="center"><img src="docs/src/assets/mockpilot-mark.svg" width="36" height="36" alt=""> MockPilot</h1>

<p align="center">
  <strong>A Rust mock server for local development and integration testing.</strong><br>
  Mock HTTP APIs, simulate slow or failing services, and see why a request didn't match.
</p>

<p align="center">
  <a href="https://github.com/mockagents/mockpilot/actions/workflows/ci.yml"><img src="https://github.com/mockagents/mockpilot/actions/workflows/ci.yml/badge.svg?branch=main" alt="Implementation CI on main"></a>
  <a href="https://github.com/mockagents/mockpilot/actions/workflows/docs.yml"><img src="https://github.com/mockagents/mockpilot/actions/workflows/docs.yml/badge.svg?branch=main" alt="Documentation build on main"></a>
  <a href="#build-and-run-from-source"><img src="https://img.shields.io/badge/Rust-1.96.0-93401e?logo=rust&amp;logoColor=white" alt="Rust 1.96.0"></a>
  <a href="#quick-start"><img src="https://img.shields.io/badge/Docker-Compose-1769AA?logo=docker&amp;logoColor=white" alt="Docker Compose"></a>
</p>

<p align="center">
  <a href="#quick-start"><strong>Quick start</strong></a> ·
  <a href="#key-features">Key features</a> ·
  <a href="https://mockagents.github.io/mockpilot/">Documentation</a> ·
  <a href="https://mockagents.github.io/mockpilot/api-reference/">Admin API</a> ·
  <a href="https://github.com/mockagents/mockpilot/issues">Issues</a>
</p>

![MockPilot dashboard showing sample checkout traffic, response codes, latency, and recent requests](.github/images/dashboard.png)

## Key features

- **[Match HTTP requests](docs/src/stub-matching.md)** by method, path, headers, query parameters, or body. Use [response templates](docs/src/response-templating.md) to echo data from a request.
- **[Import OpenAPI 3.0](docs/src/openapi-import.md)** to generate stubs and sample responses for supported operations, including paths such as `/orders/{id}`.
- **[Test retries and timeouts](docs/src/protocols/http.md)** by returning a `503` or adding a fixed or randomized delay.
- **[Model a sequence of calls](docs/src/scenarios.md)** so the same endpoint can return a pending order on the first poll and a confirmed order on the next.
- **[Debug failed requests](docs/src/monitoring.md)** in the built-in dashboard. Compare a request with the closest matching stubs, inspect incoming webhooks, and export endpoint reports as CSV or JSON.

## Quick start

Create a checkout endpoint and call it with two different HTTP methods. You'll need Git, Docker Compose, and curl in a POSIX shell. On Windows, the [PowerShell walkthrough](https://mockagents.github.io/mockpilot/quickstart/) uses a simpler `/api/hello` example.

### 1. Start MockPilot

```sh
git clone https://github.com/mockagents/mockpilot.git
cd mockpilot
docker compose -p mockpilot -f docker/docker-compose.yml up --build
```

The first run builds the server and dashboard. You can also [build from source](#build-and-run-from-source) or [use Podman](#local-containers) after cloning.

Leave the server running and open the [dashboard](http://127.0.0.1:8081/__admin/ui/). Use a second terminal for the next steps. Send **admin commands to port 8081** and **application requests to port 8080**.

### 2. Register a stub

A stub pairs a request pattern with a response. Send this one to the Admin API to make `POST /api/v1/checkout` return a checkout ID.

```sh
curl -fsS http://127.0.0.1:8081/stubs \
  -H 'Content-Type: application/json' \
  -d '{
    "name": "Create checkout",
    "request": {
      "method": "POST",
      "url": { "type": "UrlPath", "value": "/api/v1/checkout" }
    },
    "response": {
      "status": 201,
      "headers": { "Content-Type": ["application/json"] },
      "body": { "type": "Json", "value": { "id": "chk_2P7", "currency": "USD" } }
    }
  }'
```

MockPilot returns the saved stub with an assigned ID. For more examples, see the [batch and OpenAPI fixtures](fixtures/admin-contract.json).

### 3. Call the mock

```sh
curl -i -X POST http://127.0.0.1:8080/api/v1/checkout
```

Expect `201 Created` with this JSON body.

```json
{"currency":"USD","id":"chk_2P7"}
```

### 4. Diagnose a mismatch

Try the same path with `GET`. The stub only accepts `POST`, so this call returns `404 Not Found`.

```sh
curl -i http://127.0.0.1:8080/api/v1/checkout
```

Open the [request journal](http://127.0.0.1:8081/__admin/ui/journal). Select the `POST` row to inspect the response, then open the `GET` row and choose **Diagnostics**. Under **Closest registered stubs**, the URL matches and the method differs.

| POST · Matched response | GET · Near-miss diagnostics |
| :---: | :---: |
| ![The POST response shows status 201 and the checkout ID](.github/images/checkout-response.png) | ![The GET request returned 404. Diagnostics show a method mismatch and a matching URL.](.github/images/checkout-diagnostics.png) |

Press **Ctrl+C** in the first terminal to stop the server. Compose stores the SQLite database in a named volume so your stubs survive restarts.

## Build and run from source

Use Git, Rust 1.96.0, Node.js 22, npm, and your platform's [native build tools](docs/src/installation.md). From the repository root, build the UI first so the Rust binary embeds the dashboard.

```sh
npm --prefix ui ci
npm --prefix ui run build
cargo run --locked --bin mockpilot -- start --bind 127.0.0.1 --admin-bind 127.0.0.1
```

Both listeners are local to your machine. Continue with [registering a stub](#2-register-a-stub).

## Local containers

For Podman, build and run from the repository root. The Docker image format preserves the health check.

```sh
podman build --format docker -t localhost/mockpilot:dev -f docker/Dockerfile .
podman run --rm --name mockpilot-dev \
  -p 127.0.0.1:8080:8080 -p 127.0.0.1:8081:8081 \
  -v mockpilot-data:/data localhost/mockpilot:dev
```

The container listens on all internal interfaces. These commands and the [Compose file](docker/docker-compose.yml) publish both ports only on host loopback.

## Configuration

- **CLI flags** override environment variables, which override `mockpilot.toml` or the specified config file. Built-in defaults apply last. See the [configuration reference](docs/src/configuration.md).
- **Keep the Admin API local.** If you configure an [admin key](docs/src/security.md), enter it through the dashboard's connection menu and send it as `X-API-Key` on admin requests. The UI keeps the key in the current browser tab.
- **SQLite** is the default. PostgreSQL needs a connection URL and a build with `--features postgres`, which the container includes. Multiple instances sharing a database can have different routing state.
- **Pause test traffic and stop recording before a [reset](docs/src/configuration.md#reset-scope).** `POST /reset?confirm=true` deletes stubs, contracts, and journal entries. Scenario definitions remain and their state returns to `Started`.

## Current support boundaries

MockPilot is in active development. The [backlog](BACKLOG.md) tracks remaining work and [test results](BACKLOG.md#current-qualification-status).

| Area | Current scope |
| --- | --- |
| HTTP | Literal, JSON, Base64, and template responses, fixed and uniform delays, and stateful scenarios. Unsupported advanced matchers and faults are rejected. |
| OpenAPI | A subset of 3.0, including parameterized paths. Support for 3.1 and complex schemas is incomplete. |
| Monitoring | The dashboard uses up to 10,000 recent journal entries. Dedicated SSE, gRPC, and GraphQL responses bypass the journal. |
| WebSocket and SSE | Handlers have focused tests. Broader protocol and resource testing is pending. |
| gRPC and GraphQL | gRPC uses a JSON approximation without native protobuf support. GraphQL matches operations and variables with limited parsing. |
| Deployment | Native TLS termination and disabling the UI or journal are unsupported. Desktop and plugin support is experimental. |
| Verification and contracts | Request history and basic drift detection are available. Full assertion and contract workflows are pending. |

## Validation loop

Use Python 3.12 to match CI. After [building from source](#build-and-run-from-source), install the dependencies for the selected checks and run the following commands from the repository root.

```sh
python scripts/validate_backlog.py --checks smoke-lifecycle rust ui python --repeat 2
python scripts/smoke_backlog.py --binary target/debug/mockpilot --repeat 2
```

On Windows use `target/debug/mockpilot.exe`. The smoke test uses temporary storage and ports to check authentication, API payloads, matching, OpenAPI templates, embedded assets, persistence, and reset. The validation script stops on failure and records results in `target/backlog-validation`.

For Java, Node.js, Python, and Go, follow the [client conformance guide](testcontainers/CONFORMANCE.md). Run each client in turn against a disposable server because the fixtures reset it.

See the [product review](reviews/PRODUCT_REVIEW_AND_DELIVERY_PLAN_2026-12-26.md) for completion criteria. License metadata differs across components. Project-wide licensing and release procedures remain open.
