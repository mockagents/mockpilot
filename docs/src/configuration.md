# Configuration

`mockpilot start` resolves configuration in this order, from lowest to highest priority:

1. Built-in defaults.
2. The selected TOML file.
3. `MOCKPILOT_*` environment variables.
4. Options explicitly passed to `mockpilot start`.

An omitted CLI option preserves the file or environment value. The file is selected by `--config <PATH>`, then `MOCKPILOT_CONFIG`, then `mockpilot.toml` in the current working directory. A missing default file is allowed; a missing explicitly selected file is an error. Relative paths, including the SQLite path, are relative to the process working directory. Invalid values and unknown TOML fields fail startup.

The standalone `mockpilot-server` binary uses the same file and environment loading. Library and desktop callers that supply a `MockPilotConfig` directly control their own configuration; they do not automatically load this CLI configuration.

## Server options

```bash
mockpilot start --config ./mockpilot.toml --port 9090 --admin-port 9091
```

| CLI option | Environment variable | Default |
|------------|----------------------|---------|
| `--config <PATH>` | `MOCKPILOT_CONFIG` | `./mockpilot.toml`, if present |
| `-p, --port <PORT>` | `MOCKPILOT_PORT` | `8080` |
| `-a, --admin-port <PORT>` | `MOCKPILOT_ADMIN_PORT` | `8081` |
| `-b, --bind <ADDR>` | `MOCKPILOT_BIND` | `0.0.0.0` |
| `--admin-bind <ADDR>` | `MOCKPILOT_ADMIN_BIND` | `127.0.0.1` |
| `--admin-api-key <KEY>` | `MOCKPILOT_ADMIN_API_KEY` | Unset |
| `--admin-allowed-origins <ORIGINS>` | `MOCKPILOT_ADMIN_ALLOWED_ORIGINS` | Empty, permissive CORS |
| `--storage-backend <BACKEND>` | `MOCKPILOT_STORAGE_BACKEND` | `sqlite` |
| `--storage-path <PATH>` | `MOCKPILOT_STORAGE_PATH` | `mockpilot.db` |
| `--postgres-url <URL>` | `MOCKPILOT_POSTGRES_URL` | Unset |
| `--journal-max-entries <COUNT>` | `MOCKPILOT_JOURNAL_MAX_ENTRIES` | `10000` |

Allowed storage backends are `sqlite`, `postgres`, and `memory`. CORS origins are comma-separated exact origins, for example `http://localhost:5173,https://mockpilot.example.com`; do not include a trailing slash, path, credentials, or query. A CORS restriction does not replace API authentication.

These additional environment settings have no dedicated start option:

| Environment variable | TOML field | Default |
|----------------------|------------|---------|
| `MOCKPILOT_PROXY_CONNECT_TIMEOUT_SECS` | `recording.proxy_connect_timeout_secs` | `5` |
| `MOCKPILOT_PROXY_TIMEOUT_SECS` | `recording.proxy_timeout_secs` | `30` |
| `MOCKPILOT_JOURNAL_ENABLED` | `journal.enabled` | `true`; disabling is unsupported |
| `MOCKPILOT_UI_ENABLED` | `ui.enabled` | `true`; disabling is unsupported |
| `MOCKPILOT_TLS_ENABLED` | `tls.enabled` | `false`; enabling is unsupported |

Boolean environment values use `true` or `false`. Journal capacity and proxy timeouts must be greater than zero. Unsupported switches fail startup rather than being ignored.

## Configuration file

This example lists the supported sections and their default values. Keep API keys and database credentials out of committed configuration; supply them through the environment when needed.

```toml
[server]
port = 8080
admin_port = 8081
bind = "0.0.0.0"
admin_bind = "127.0.0.1"
admin_allowed_origins = []
# admin_api_key is optional; prefer MOCKPILOT_ADMIN_API_KEY

[storage]
backend = "sqlite"
path = "mockpilot.db"
# postgres_url is required for postgres; prefer MOCKPILOT_POSTGRES_URL

[journal]
enabled = true
max_entries = 10000

[recording]
sensitive_headers = ["Authorization", "X-API-Key", "Cookie"]
auto_deduplicate = true
proxy_connect_timeout_secs = 5
proxy_timeout_secs = 30

[ui]
enabled = true

[tls]
enabled = false
```

`tls.enabled = true`, `ui.enabled = false`, and `journal.enabled = false` are not implemented and are rejected. The reserved `tls.cert` and `tls.key` fields do not enable HTTPS. Use a trusted TLS reverse proxy when HTTPS is required.

The recording header list and deduplication setting are configurable through TOML. Header exclusion combines this list with per-session sensitive headers; see [Recording](recording-playback.md). Current deduplication compares method, path, and body; query and header differences do not create distinct signatures. Proxy connect and overall request timeouts bound forwarding requests.

`journal.max_entries` controls HTTP journal pruning. WebSocket journal retention does not yet apply the same limit.

## Admin access and dashboard

The mock listener defaults to all interfaces (`0.0.0.0:8080`). The admin listener defaults to localhost (`127.0.0.1:8081`) and has no API key until one is configured. See [Security](security.md) before exposing admin access.

With `MOCKPILOT_ADMIN_API_KEY` set, admin APIs require `X-API-Key: <key>` or `Authorization: Bearer <key>`. Keys must be nonempty printable ASCII with no whitespace. `/health`, `/version`, and the dashboard shell and assets under `/__admin/ui/` remain public so the sign-in form can load. The dashboard requests protected API data only with the entered key.

Open `http://127.0.0.1:8081/__admin/ui/` and enter the key in the sidebar. It is stored in `sessionStorage` for that tab, never in the URL. Dashboard API and WebSocket connections use the same origin and port as the page. Browser WebSockets authenticate in their first message within five seconds; header-authenticated API clients remain supported.

For UI development, `npm run dev` in `ui` proxies `/api` and WebSocket requests to `http://127.0.0.1:8081`. Set `MOCKPILOT_ADMIN_URL` when starting Vite to use another admin origin.

## Reset scope

`POST /reset?confirm=true` is a destructive admin operation. It requires the configured admin API key; omitting `confirm=true` returns an error without resetting data.

| State | Effect of a successful confirmed reset |
|-------|---------------------------------------|
| HTTP, SSE, WebSocket, GraphQL and gRPC stub definitions | Deleted |
| Contracts | Deleted |
| Request journal | Cleared |
| Scenario definitions, states and transitions | Retained; each scenario's current state returns to the initial `Started` state |

Recording sessions are not stopped by this endpoint. Stop recording through its controls and pause mock/admin writes before resetting. Atomic isolation from concurrent requests or recordings and recovery after a partial storage failure remain open; see `BACKLOG.md` in the source repository.

## Import and export clients

`mockpilot import` and `mockpilot export` connect to an already running admin API. They do not load server TOML settings or infer an admin URL from `MOCKPILOT_ADMIN_PORT`.

| Client option | Environment variable | Default |
|---------------|----------------------|---------|
| `--admin-url <URL>` | `MOCKPILOT_ADMIN_URL` | `http://127.0.0.1:8081` |
| `--admin-api-key <KEY>` | `MOCKPILOT_ADMIN_API_KEY` | Unset |
| `--timeout-secs <SECONDS>` | None | `30` |

Explicit client options override environment values. URLs must use HTTP or HTTPS without embedded credentials, queries, or fragments. A reverse-proxy base path is supported, for example `https://mockpilot.example.com/admin`. Redirects are not followed. The request timeout must be greater than zero.

```bash
# Set MOCKPILOT_ADMIN_API_KEY in your environment for a protected server.
mockpilot import ./stubs --admin-url http://127.0.0.1:9091 --timeout-secs 10
mockpilot export --output stubs.json --admin-url http://127.0.0.1:9091
```

Import accepts a JSON or YAML file, or the JSON/YAML files directly inside a directory. Files contain a native HTTP stub or an array of native HTTP stubs. Export writes the HTTP stub collection as a JSON array; these commands do not export other protocol stub collections or the journal.

## Storage and persistence

| Backend | Persistence | Requirements and intended use |
|---------|-------------|-------------------------------|
| SQLite (default) | Local database file | Development, CI, and one server instance |
| PostgreSQL | PostgreSQL database | A build with the `postgres` feature and an explicit connection URL |
| Memory | None | Disposable tests and ephemeral mocks |

```bash
# A disposable server
mockpilot start --storage-backend memory

# A selected SQLite file; create its parent directory first
mockpilot start --storage-path ./data/mockpilot.db

# Build the CLI with PostgreSQL support
cargo build --release -p mockpilot-cli --features postgres
# Set MOCKPILOT_POSTGRES_URL in your environment, then run that binary
target/release/mockpilot start --storage-backend postgres
```

Selecting PostgreSQL without compiled support or a valid connection URL fails startup; it does not fall back to memory. A PostgreSQL URL must use `postgres://` or `postgresql://` and include a host. The packaged image's enabled features depend on its build; do not assume every release artifact includes PostgreSQL.

SQLite and PostgreSQL have stores for HTTP, SSE, WebSocket, GraphQL and gRPC stubs, scenarios, the journal, and contracts. HTTP routing indexes are rebuilt from storage at startup. Multiple servers sharing PostgreSQL do not synchronize their in-memory routing indexes, so coherent multi-instance operation is not currently supported. Memory storage loses all data when the process stops.

## Ports

The mock port receives requests from the application under test. The admin port manages stubs, journal, scenarios, recording and other administration, and serves the dashboard. Separate listeners keep these routes apart; they still share process resources and storage.
