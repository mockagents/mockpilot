# Configuration

MockPilot can be configured through CLI arguments, environment variables, or a configuration file.

## CLI Arguments

```bash
mockpilot start [OPTIONS]

Options:
  -p, --port <PORT>              Mock server port [default: 8080] [env: MOCKPILOT_PORT]
  -a, --admin-port <ADMIN_PORT>  Admin API port [default: 8081] [env: MOCKPILOT_ADMIN_PORT]
  -b, --bind <BIND>              Mock server bind address [default: 0.0.0.0] [env: MOCKPILOT_BIND]
      --admin-bind <ADDR>        Admin API bind address [default: 127.0.0.1] [env: MOCKPILOT_ADMIN_BIND]
      --admin-api-key <KEY>      Optional admin API key [env: MOCKPILOT_ADMIN_API_KEY]
```

> **Security defaults:** the mock server binds to all interfaces (`0.0.0.0`) so your
> app-under-test and other containers can reach it, but the **admin API binds to
> `127.0.0.1` (localhost only)** because it is powerful and unauthenticated by
> default. See [Security](security.md) before exposing it.

## Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `MOCKPILOT_PORT` | Port for the mock server | `8080` |
| `MOCKPILOT_ADMIN_PORT` | Port for the admin API | `8081` |
| `MOCKPILOT_BIND` | Bind address for the mock server | `0.0.0.0` |
| `MOCKPILOT_ADMIN_BIND` | Bind address for the admin API (localhost-only by default) | `127.0.0.1` |
| `MOCKPILOT_ADMIN_API_KEY` | If set, admin requests must present this key (see [Security](security.md)) | (none) |
| `MOCKPILOT_ADMIN_ALLOWED_ORIGINS` | Comma-separated CORS origins for the admin API; empty = permissive | (none) |
| `MOCKPILOT_STORAGE_BACKEND` | Storage backend: `sqlite`, `postgres`, or `memory` | `sqlite` |
| `MOCKPILOT_STORAGE_PATH` | Path to SQLite database file | `mockpilot.db` |
| `MOCKPILOT_POSTGRES_URL` | PostgreSQL connection string | (none) |

### Example: SQLite storage (default)

```bash
MOCKPILOT_PORT=8080 \
MOCKPILOT_ADMIN_PORT=8081 \
MOCKPILOT_STORAGE_BACKEND=sqlite \
MOCKPILOT_STORAGE_PATH=./data/mockpilot.db \
mockpilot start
```

### Example: PostgreSQL storage

```bash
MOCKPILOT_STORAGE_BACKEND=postgres \
MOCKPILOT_POSTGRES_URL=postgresql://user:pass@localhost:5432/mockpilot \
mockpilot start
```

### Example: In-memory storage (no persistence)

```bash
MOCKPILOT_STORAGE_BACKEND=memory mockpilot start
```

## Configuration File

MockPilot supports a TOML configuration file. By default, it looks for `mockpilot.toml` in the current directory.

```toml
[server]
port = 8080
admin_port = 8081
bind = "0.0.0.0"          # mock server interface
admin_bind = "127.0.0.1"  # admin API interface (localhost-only by default)
# admin_api_key = "change-me"  # require this key on admin requests when set

[tls]
enabled = false
# cert = "/path/to/cert.pem"
# key = "/path/to/key.pem"

[storage]
backend = "sqlite"    # "sqlite", "postgres", or "memory"
path = "mockpilot.db"
# postgres_url = "postgresql://user:pass@localhost:5432/mockpilot"

[journal]
enabled = true
max_entries = 10000

[recording]
sensitive_headers = ["Authorization", "X-API-Key", "Cookie"]
auto_deduplicate = true
proxy_connect_timeout_secs = 5   # connect timeout for the recording proxy
proxy_timeout_secs = 30          # overall request timeout for the recording proxy

[ui]
enabled = true
```

## Configuration Sections

### Server

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `port` | u16 | `8080` | Port for the mock server that receives application requests |
| `admin_port` | u16 | `8081` | Port for the admin API used for managing stubs |
| `bind` | String | `"0.0.0.0"` | Network interface for the **mock** server |
| `admin_bind` | String | `"127.0.0.1"` | Network interface for the **admin** API. Localhost-only by default — see [Security](security.md) |
| `admin_api_key` | String | (none) | When set, every admin request must present this key via `X-API-Key` or `Authorization: Bearer <key>` (`/health` and `/version` are exempt) |
| `admin_allowed_origins` | Vec\<String\> | `[]` | Allowed CORS origins for the admin API. Empty = permissive (any origin); set to restrict cross-origin browser access |

### TLS

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `enabled` | bool | `false` | Enable HTTPS for the mock server |
| `cert` | String | (none) | Path to the TLS certificate file (PEM format) |
| `key` | String | (none) | Path to the TLS private key file (PEM format) |

### Storage

MockPilot supports three storage backends:

| Backend | Persistence | Best For |
|---------|-------------|----------|
| **SQLite** (default) | Yes | Development, CI, single-instance deployments |
| **PostgreSQL** | Yes | Production, multi-instance deployments |
| **Memory** | No | Tests, ephemeral mocks |

**SQLite features:**
- WAL (Write-Ahead Logging) mode for concurrent reads
- Connection pooling via r2d2
- Indexed queries on url_path, method, timestamp, and stub_id
- Automatic schema migration on startup
- Batch transaction support
- Auto-eviction of old journal entries

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `backend` | String | `"sqlite"` | Storage backend to use |
| `path` | String | `"mockpilot.db"` | Path to the SQLite database file |
| `postgres_url` | String | (none) | PostgreSQL connection URL |

### Journal

The request journal records every incoming request and the matched response for debugging and verification.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `enabled` | bool | `true` | Enable request journal recording |
| `max_entries` | u64 | `10000` | Maximum number of journal entries to keep |

### Recording

The recording engine captures real API interactions and converts them to stubs.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `sensitive_headers` | Vec\<String\> | `["Authorization", "X-API-Key", "Cookie"]` | Headers to exclude from recorded stubs (callers can add more per-session — see [Recording](recording-playback.md)) |
| `auto_deduplicate` | bool | `true` | Skip recording duplicate method+path+body combinations |
| `proxy_connect_timeout_secs` | u64 | `5` | Connect timeout for the recording proxy HTTP client |
| `proxy_timeout_secs` | u64 | `30` | Overall request timeout for the recording proxy (prevents a slow/unreachable target from hanging requests) |

### UI

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `enabled` | bool | `true` | Serve the built-in web dashboard at `/__admin/ui` |

## Dual-Port Architecture

MockPilot runs two separate HTTP servers:

1. **Mock port (default 8080)** -- Receives application traffic and returns stubbed responses. This is the port your application under test should point to.

2. **Admin port (default 8081)** -- Provides the REST API for managing stubs, viewing the journal, importing OpenAPI specs, and controlling scenarios. The web UI is also served from this port.

This separation ensures that admin traffic never interferes with mock traffic and vice versa.

## Persistence

With SQLite or PostgreSQL storage, **all stub types are persisted** across restarts — HTTP stubs plus SSE, WebSocket, GraphQL, and gRPC stubs, scenarios, the journal, and contracts. When the server starts, it loads existing stubs from the database and rebuilds the in-memory trie index for fast routing.

With in-memory storage, all data is lost when the server stops. This is useful for running tests where you want a clean state each time.
