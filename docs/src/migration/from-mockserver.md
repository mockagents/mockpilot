# Migrating from MockServer

This guide helps you migrate from MockServer to MockPilot. While both are API mock servers, they have different API formats, feature sets, and architectures.

## Key Differences

### Architecture

| | MockServer | MockPilot |
|---|------------|-----------|
| Language | Java | Rust |
| Ports | Single port | Dual port (mock + admin) |
| Admin prefix | `/mockserver` | None (separate port) |
| Configuration | Java API or JSON | JSON, TOML, CLI, env vars |
| Storage | In-memory only | SQLite, PostgreSQL, Memory |

### Admin API URLs

| Operation | MockServer | MockPilot |
|-----------|------------|-----------|
| Create expectation | `PUT /mockserver/expectation` | `POST /stubs` |
| List expectations | `PUT /mockserver/retrieve?type=ACTIVE_EXPECTATIONS` | `GET /stubs` |
| Clear expectations | `PUT /mockserver/clear` | `POST /reset?confirm=true` |
| Verify requests | `PUT /mockserver/verify` | `GET /journal` |
| Reset | `PUT /mockserver/reset` | `POST /reset?confirm=true` |

### Stub/Expectation Format

#### MockServer Format

```json
{
  "httpRequest": {
    "method": "GET",
    "path": "/api/users",
    "queryStringParameters": {
      "page": ["1"]
    },
    "headers": {
      "Accept": ["application/json"]
    }
  },
  "httpResponse": {
    "statusCode": 200,
    "headers": {
      "Content-Type": ["application/json"]
    },
    "body": {
      "type": "JSON",
      "json": "{\"id\": 1, \"name\": \"Alice\"}"
    }
  },
  "times": {
    "remainingTimes": 1,
    "unlimited": false
  }
}
```

#### MockPilot Format

```json
{
  "request": {
    "method": "GET",
    "url": {"type": "UrlPath", "value": "/api/users"},
    "queryParams": {
      "page": {"type": "EqualTo", "value": "1"}
    },
    "headers": {
      "Accept": {"type": "EqualTo", "value": "application/json"}
    }
  },
  "response": {
    "status": 200,
    "headers": {
      "Content-Type": ["application/json"]
    },
    "body": {
      "type": "Json",
      "value": {"id": 1, "name": "Alice"}
    }
  }
}
```

Key differences:
- **Field naming**: MockServer uses `httpRequest`/`httpResponse`. MockPilot uses `request`/`response`.
- **Query params**: MockServer uses string arrays. MockPilot uses `StringPattern` for flexible matching.
- **Headers in requests**: MockServer uses string arrays for matching. MockPilot uses `StringPattern`.
- **Body**: MockPilot body `Json` type takes an actual JSON value, not a stringified JSON.
- **Times/count**: MockServer has built-in `times` limiting. MockPilot tracks hit count but does not limit matches.

## Feature Comparison

| Feature | MockServer | MockPilot |
|---------|------------|-----------|
| Matching | Basic string/regex | 15 types + AND/OR/NOT combinators |
| Routing | Linear scan | Trie-based O(log n) |
| Protocols | HTTP, HTTPS | HTTP, WebSocket, SSE, gRPC, GraphQL |
| Web UI | Basic | Full dashboard with live updates |
| Contract testing | None | Built-in drift detection |
| OpenAPI import | None | Built-in with fake data |
| Response templating | Mustache | Handlebars (9 custom helpers) |
| Recording | Proxy mode | Smart recording (dedup, sanitize) |
| Scenarios | Expectation sequencing | Full state machine with timeouts |
| Storage | Memory only | SQLite, PostgreSQL, Memory |
| Startup time | 1-3 seconds (JVM) | <50ms |

## Migration Steps

1. **Deploy MockPilot**: Start MockPilot on your desired ports. Note the separate mock port (8080) and admin port (8081).

2. **Convert expectations**: Transform MockServer expectations to MockPilot stub format:
   - Rename `httpRequest` to `request` and `httpResponse` to `response`
   - Convert `path` to `url: {"type": "UrlPath", "value": "..."}`
   - Convert header/query arrays to `StringPattern` objects
   - Convert body format to MockPilot's tagged union

3. **Update client code**: Change the base URL from `http://host:port/mockserver/expectation` to `http://host:admin-port/stubs`

4. **Import stubs**: Use the admin API or CLI to import converted stubs:
   ```bash
   mockpilot import ./converted-stubs/
   ```

5. **Verify**: Run your test suite against the MockPilot mock port and check the journal for any unmatched requests.

6. **Leverage new features**: Consider using MockPilot's advanced features:
   - Logical pattern combinators for complex matching
   - OpenAPI import for automatic stub generation
   - Contract testing for drift detection
   - WebSocket/SSE/gRPC/GraphQL protocol support
