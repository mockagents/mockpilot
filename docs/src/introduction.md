# MockPilot

**Fast, feature-rich API mock server built in Rust.**

MockPilot is a next-generation API mock server designed to replace WireMock and MockServer with better performance, a free web UI, multi-protocol support, and built-in contract testing. It is built from the ground up in Rust using Axum, with a React-based admin dashboard.

## Why MockPilot?

| Feature | MockPilot | WireMock | MockServer |
|---------|-----------|----------|------------|
| **Routing performance** | O(log n) trie-based | O(n) linear scan | O(n) linear scan |
| **Pattern types** | 15 + combinators | 30+ separate classes | Limited |
| **Protocols** | HTTP, WebSocket, SSE, gRPC, GraphQL | HTTP only | HTTP only |
| **Contract testing** | Built-in drift detection | Requires separate tools | None |
| **Web UI** | Free, built-in | Paid (WireMock Cloud) | Basic |
| **OpenAPI import** | Built-in with fake data | Plugin | None |
| **Storage** | SQLite, PostgreSQL, Memory | File-based | Memory |
| **Binary size** | ~15 MB | ~70 MB (JVM) | ~50 MB (JVM) |
| **Startup time** | <50ms | 2-5 seconds | 1-3 seconds |

## Key Features

- **Trie-based stub matching** with weighted scoring and early termination
- **15 pattern types** including JSON, JSONPath, JSON Schema, regex, and logical combinators (AND/OR/NOT)
- **Response templating** with Handlebars, 9 custom helpers, and 20+ faker data types
- **Multi-protocol support** for HTTP, WebSocket, SSE, gRPC, and GraphQL
- **Contract testing** with automatic drift detection and severity classification
- **Smart recording** with auto-deduplication and sensitive header filtering
- **OpenAPI 3.0/3.1 import** with automatic stub generation and realistic fake data
- **Stateful scenarios** with namespace isolation, timeouts, and state machine visualization
- **Built-in web UI** with live request log, stub manager, and OpenAPI importer
- **SQLite and PostgreSQL** storage backends with connection pooling
- **CLI and Docker** deployment options

## Architecture

MockPilot is organized as a Rust workspace with 8 crates:

```
mockpilot/
├── mockpilot-core       # Matching engine, stubs, scenarios, templates, recording
├── mockpilot-storage    # Storage traits + SQLite/Memory/PostgreSQL backends
├── mockpilot-protocol   # HTTP, WebSocket, SSE, gRPC, GraphQL handlers
├── mockpilot-openapi    # OpenAPI parser + stub auto-generator
├── mockpilot-admin      # REST API for stub CRUD, journal, scenarios
├── mockpilot-server     # Server binary (dual-port: mock + admin)
├── mockpilot-cli        # CLI binary (start, import, export, version)
└── mockpilot-plugin     # Unified plugin trait
```

**Request flow:**

1. HTTP request arrives on the mock port (default 8080)
2. `HttpHandler::handle_request` receives the request
3. `StubRouter::find_candidates` performs trie lookup for O(log n) routing
4. `RequestPattern::match_request` scores candidates with weighted matching
5. Best matching stub's `ResponseDefinition` is selected
6. Template engine renders the response (if templating is enabled)
7. Response is returned to the client (with optional delay/fault injection)

## Quick Example

Start MockPilot:

```bash
mockpilot start
```

Create a stub:

```bash
curl -X POST http://localhost:8081/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "request": {
      "method": "GET",
      "url": {"type": "UrlPath", "value": "/api/hello"}
    },
    "response": {
      "status": 200,
      "body": {"type": "Literal", "value": "Hello, World!"},
      "headers": {
        "Content-Type": ["text/plain"]
      }
    }
  }'
```

Call the mock:

```bash
curl http://localhost:8080/api/hello
# => Hello, World!
```
