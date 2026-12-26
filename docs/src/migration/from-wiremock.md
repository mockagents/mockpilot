# Migrating from WireMock

This guide helps you migrate from WireMock to MockPilot. While many concepts are similar, there are key differences in API format, URL structure, and feature set.

## Key Differences

### Admin API URL

| | WireMock | MockPilot |
|---|---------|-----------|
| Base URL | `http://localhost:8080/__admin` | `http://localhost:8081` |
| List stubs | `GET /__admin/mappings` | `GET /stubs` |
| Create stub | `POST /__admin/mappings` | `POST /stubs` |
| Get stub | `GET /__admin/mappings/{id}` | `GET /stubs/{id}` |
| Delete stub | `DELETE /__admin/mappings/{id}` | `DELETE /stubs/{id}` |
| Journal | `GET /__admin/requests` | `GET /journal` |
| Reset | `POST /__admin/reset` | `POST /reset?confirm=true` |
| Health | `GET /__admin/health` | `GET /health` |

**Important**: MockPilot uses a separate admin port (default 8081) rather than a `/__admin` prefix on the mock port. This cleanly separates admin and mock traffic.

### Stub JSON Format

#### WireMock Format

```json
{
  "request": {
    "method": "GET",
    "urlPath": "/api/users"
  },
  "response": {
    "status": 200,
    "headers": {
      "Content-Type": "application/json"
    },
    "jsonBody": {"id": 1, "name": "Alice"}
  }
}
```

#### MockPilot Format

```json
{
  "request": {
    "method": "GET",
    "url": {"type": "UrlPath", "value": "/api/users"}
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
- **URL matching**: WireMock uses `urlPath`, `url`, `urlPattern`, `urlPathPattern` as separate fields. MockPilot uses a single `url` field with a `type` discriminator (`UrlPath`, `Url`, `UrlRegex`, `UrlPathRegex`, `UrlPathTemplate`, `Any`).
- **Headers**: WireMock uses `string` values. MockPilot uses `string[]` (arrays) to support multi-value headers.
- **Body**: WireMock uses `jsonBody`, `body`, `base64Body`, `bodyFileName` as separate fields. MockPilot uses a single `body` field with a `type` discriminator (`Json`, `Literal`, `Base64`, `File`, `Template`).

### Pattern Matching

#### WireMock

WireMock uses 30+ separate Java classes for patterns:

```json
{
  "request": {
    "headers": {
      "Content-Type": {
        "equalTo": "application/json"
      }
    },
    "bodyPatterns": [
      {"matchesJsonPath": "$.name"}
    ]
  }
}
```

#### MockPilot

MockPilot uses a single `StringPattern` enum with a `type` tag:

```json
{
  "request": {
    "headers": {
      "Content-Type": {"type": "EqualTo", "value": "application/json"}
    },
    "bodyPatterns": [
      {"type": "MatchesJsonPath", "value": "$.name"}
    ]
  }
}
```

Additionally, MockPilot adds logical combinators (AND/OR/NOT) that WireMock lacks:

```json
{
  "type": "And",
  "value": [
    {"type": "Contains", "value": "user"},
    {"type": "Not", "value": {"type": "Contains", "value": "admin"}}
  ]
}
```

### Response Templating

Both use Handlebars syntax. MockPilot templates are largely compatible:

| Feature | WireMock | MockPilot |
|---------|----------|-----------|
| Request URL | `{{request.url}}` | `{{request.url}}` |
| Request method | `{{request.requestLine.method}}` | `{{request.method}}` |
| Request body | `{{request.body}}` | `{{request.body}}` |
| Headers | `{{request.headers.X-Id}}` | `{{request.headers.X-Id}}` |
| Query params | `{{request.query.page}}` | `{{request.query.page}}` |
| Now | `{{now}}` | `{{now}}` |
| Random | `{{randomValue}}` | `{{randomValue}}` |
| JSON Path | `{{jsonPath request.body '$.name'}}` | `{{jsonPath request.body "$.name"}}` |

MockPilot adds helpers not available in WireMock:
- `{{faker "name"}}` -- 20+ realistic fake data types
- `{{math 10 "+" 5}}` -- Arithmetic operations
- `{{base64 value}}` -- Base64 encoding
- `{{urlEncode value}}` -- URL encoding
- `{{size collection}}` -- Collection size

## Feature Comparison

| Feature | WireMock | MockPilot |
|---------|----------|-----------|
| Stub matching | O(n) linear scan | O(log n) trie + weighted scoring |
| Pattern types | 30+ separate classes | 15 types + AND/OR/NOT combinators |
| Protocols | HTTP only | HTTP, WebSocket, SSE, gRPC, GraphQL |
| Contract testing | Requires external tools | Built-in drift detection |
| Web UI | Paid (WireMock Cloud) | Free, built-in |
| OpenAPI import | Plugin (limited) | Built-in with fake data generation |
| Recording | Basic | Smart (dedup, sanitize, auto-JSON) |
| Scenarios | Basic (no isolation, no timeouts) | Namespaces, timeouts, visualization |
| Storage | File-based | SQLite, PostgreSQL, Memory |
| Plugin system | 13+ extension types | Single unified trait |
| Near-miss debugging | Basic | Levenshtein distance + per-field explanation |
| Response delay | Fixed, uniform, log-normal | Fixed, uniform, log-normal, chunked dribble |
| Fault injection | 3 types | 4 types (+ random data) |

## Migration Steps

1. **Update the base URL**: Change from `http://host:port/__admin/mappings` to `http://host:admin-port/stubs`

2. **Convert stub JSON**: Transform the URL matching, body, and header format as shown above

3. **Update pattern syntax**: Replace WireMock's flat pattern fields with MockPilot's tagged union format

4. **Update template references**: Change `{{request.requestLine.method}}` to `{{request.method}}`

5. **Test your stubs**: Import all stubs and verify they match correctly

6. **Optional: Leverage new features**: Take advantage of combinators, multi-protocol support, and built-in contract testing
