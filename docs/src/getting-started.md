# Getting Started

This guide will walk you through installing MockPilot, creating your first stub, and verifying it works.

## Installation

### From Source (Cargo)

If you have Rust installed, you can build MockPilot from source:

```bash
git clone https://github.com/mockpilot/mockpilot.git
cd mockpilot
cargo build --release
```

The binary will be at `target/release/mockpilot`. You can copy it to your PATH:

```bash
# Linux/macOS
cp target/release/mockpilot /usr/local/bin/

# Or run directly
./target/release/mockpilot start
```

### Docker

Pull and run the official Docker image:

```bash
docker run -d \
  --name mockpilot \
  -p 8080:8080 \
  -p 8081:8081 \
  -v mockpilot-data:/data \
  mockpilot/mockpilot:latest
```

Or use Docker Compose:

```bash
cd docker
docker compose up -d
```

### Desktop App

MockPilot is also available as a desktop application built with Tauri. Download the installer for your platform from the [releases page](https://github.com/mockpilot/mockpilot/releases).

## Starting the Server

MockPilot runs on two ports:

- **Mock port (8080)**: Receives requests and returns stubbed responses
- **Admin port (8081)**: Provides the REST API for managing stubs, viewing the journal, and controlling the server

Start with default settings:

```bash
mockpilot start
```

Start with custom ports:

```bash
mockpilot start --port 9090 --admin-port 9091
```

Start with environment variables:

```bash
MOCKPILOT_PORT=9090 MOCKPILOT_ADMIN_PORT=9091 mockpilot start
```

You should see output like:

```
MockPilot starting...
  Mock server:  http://0.0.0.0:8080
  Admin API:    http://127.0.0.1:8081
  Storage:      SQLite (mockpilot.db)
  Web UI:       http://127.0.0.1:8081/__admin/ui
```

> The admin API binds to `127.0.0.1` by default. To reach it from another host
> or container, set `--admin-bind 0.0.0.0` (and ideally `--admin-api-key`). See
> [Security](security.md).

## Verify the Server is Running

Check the health endpoint:

```bash
curl http://localhost:8081/health
```

Response:

```json
{"status": "ok"}
```

Check the version:

```bash
curl http://localhost:8081/version
```

Response:

```json
{"version": "0.1.0"}
```

## Create Your First Stub

Let's create a simple stub that responds with a JSON user when GET /api/users/1 is called.

### Step 1: Create the Stub

```bash
curl -X POST http://localhost:8081/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "request": {
      "method": "GET",
      "url": {"type": "UrlPath", "value": "/api/users/1"}
    },
    "response": {
      "status": 200,
      "headers": {
        "Content-Type": ["application/json"]
      },
      "body": {
        "type": "Json",
        "value": {
          "id": 1,
          "name": "Alice Johnson",
          "email": "alice@example.com"
        }
      }
    }
  }'
```

The response will include the created stub with its auto-generated ID:

```json
{
  "id": "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
  "name": null,
  "priority": 5,
  "request": {
    "method": "GET",
    "url": {"type": "UrlPath", "value": "/api/users/1"}
  },
  "response": {
    "status": 200,
    "headers": {"Content-Type": ["application/json"]},
    "body": {"type": "Json", "value": {"id": 1, "name": "Alice Johnson", "email": "alice@example.com"}}
  },
  "persistent": true,
  "hitCount": 0,
  "createdAt": "2025-01-15T10:30:00Z",
  "updatedAt": "2025-01-15T10:30:00Z"
}
```

### Step 2: Call the Mock

Now send a request to the mock port:

```bash
curl http://localhost:8080/api/users/1
```

Response:

```json
{
  "id": 1,
  "name": "Alice Johnson",
  "email": "alice@example.com"
}
```

### Step 3: Verify in the Journal

Every request is logged in the journal. Check it:

```bash
curl http://localhost:8081/journal
```

### Step 4: List All Stubs

```bash
curl http://localhost:8081/stubs
```

```json
{
  "stubs": [
    {
      "id": "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
      "request": { ... },
      "response": { ... },
      "hitCount": 1
    }
  ],
  "total": 1
}
```

## Using the Web UI

MockPilot includes a built-in web dashboard. Open your browser and navigate to:

```
http://localhost:8081/__admin/ui
```

The dashboard provides:

- **Dashboard** -- Live request log with 3-second auto-refresh, stat cards showing status, stub count, journal entries, and match rate
- **Stub Manager** -- List, search, filter, create, edit, and delete stubs with a JSON editor
- **Request Journal** -- Expandable request/response inspector with headers, body, and match explanation
- **OpenAPI Importer** -- Drag-and-drop file upload or paste an OpenAPI spec to auto-generate stubs
- **Settings** -- Server info, danger zone (reset all data), and about information

## CLI Commands

MockPilot provides several CLI commands:

```bash
# Start the server
mockpilot start [--port 8080] [--admin-port 8081] [--bind 0.0.0.0] \
               [--admin-bind 127.0.0.1] [--admin-api-key <KEY>]

# Import stubs from files (JSON or YAML)
mockpilot import ./stubs/
mockpilot import ./my-stub.json

# Export all stubs to a file
mockpilot export -o stubs.json

# Show version
mockpilot version
```

## Next Steps

- [Configuration](configuration.md) -- Learn about all configuration options
- [Security](security.md) -- Bind addresses, admin API keys, and SSRF protection
- [Stub Matching](stub-matching.md) -- Understand the powerful pattern matching system
- [Response Templating](response-templating.md) -- Create dynamic responses
- [OpenAPI Import](openapi-import.md) -- Auto-generate stubs from your API spec
- [Admin API Reference](api-reference.md) -- Full API documentation
