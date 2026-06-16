# Configuration

MockPilot can be configured through CLI arguments, environment variables, or a configuration file.

## CLI Arguments

```bash
mockpilot start [OPTIONS]

Options:
  -p, --port <PORT>              Mock server port [default: 8080] [env: MOCKPILOT_PORT]
  -a, --admin-port <ADMIN_PORT>  Admin API port [default: 8081] [env: MOCKPILOT_ADMIN_PORT]
  -b, --bind <BIND>              Bind address [default: 0.0.0.0]
```

## Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `MOCKPILOT_PORT` | Port for the mock server | `8080` |
| `MOCKPILOT_ADMIN_PORT` | Port for the admin API | `8081` |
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
bind = "0.0.0.0"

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

[ui]
enabled = true
```

## Configuration Sections

### Server

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `port` | u16 | `8080` | Port for the mock server that receives application requests |
| `admin_port` | u16 | `8081` | Port for the admin API used for managing stubs |
| `bind` | String | `"0.0.0.0"` | Network interface to bind to |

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
| `sensitive_headers` | Vec\<String\> | `["Authorization", "X-API-Key", "Cookie"]` | Headers to exclude from recorded stubs |
| `auto_deduplicate` | bool | `true` | Skip recording duplicate method+path+body combinations |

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

With SQLite or PostgreSQL storage, stubs are persisted across server restarts. When the server starts, it loads all existing stubs from the database and rebuilds the in-memory trie index for fast routing.

With in-memory storage, all data is lost when the server stops. This is useful for running tests where you want a clean state each time.
