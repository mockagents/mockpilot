# HTTP Protocol

HTTP is MockPilot's primary protocol. The mock server listens for HTTP requests on the mock port (default 8080) and returns stubbed responses based on pattern matching.

## Request Handling Pipeline

1. **Receive request** -- Axum HTTP server accepts the incoming request
2. **Parse request** -- Method, URL, headers, query params, cookies, and body are extracted into an `IncomingRequest` struct
3. **Find candidates** -- `StubRouter::find_candidates` performs trie lookup for exact URL matches, then falls back to regex/template patterns
4. **Score candidates** -- Each candidate stub is scored with weighted matching (method=10, URL=10, body=5, query=2, headers=1, cookies=1)
5. **Select best match** -- Highest scoring stub wins, with priority as tiebreaker
6. **Check scenario state** -- If the stub references a scenario, verify the scenario is in the required state
7. **Render response** -- If the response body is a Template, run it through the Handlebars engine
8. **Apply delay** -- If a delay is configured, wait before sending the response
9. **Inject fault** -- If a fault is configured, return the appropriate error response
10. **Record in journal** -- Log the request/response pair in the journal for debugging

## Response Types

### Literal Body

A static string response:

```json
{
  "response": {
    "status": 200,
    "body": {"type": "Literal", "value": "Hello, World!"}
  }
}
```

### JSON Body

A JSON value (automatically serialized):

```json
{
  "response": {
    "status": 200,
    "body": {
      "type": "Json",
      "value": {"id": 1, "name": "Alice"}
    }
  }
}
```

### Template Body

A Handlebars template rendered with request context:

```json
{
  "response": {
    "status": 200,
    "body": {
      "type": "Template",
      "value": "Hello, {{jsonPath request.body \"$.name\"}}!"
    }
  }
}
```

### Base64 Body

Binary data encoded as base64:

```json
{
  "response": {
    "status": 200,
    "body": {"type": "Base64", "value": "SGVsbG8sIFdvcmxkIQ=="}
  }
}
```

### File Body

Read response body from a file:

```json
{
  "response": {
    "status": 200,
    "body": {"type": "File", "value": "/path/to/response.json"}
  }
}
```

## Delay Injection

Simulate slow responses with delay specifications:

### Fixed Delay

```json
{
  "response": {
    "delay": {"type": "Fixed", "milliseconds": 2000}
  }
}
```

### Uniform Random Delay

```json
{
  "response": {
    "delay": {"type": "Uniform", "lower": 500, "upper": 2000}
  }
}
```

### Log-Normal Delay

Simulates real-world latency distribution:

```json
{
  "response": {
    "delay": {"type": "LogNormal", "median": 100.0, "sigma": 0.4}
  }
}
```

### Chunked Dribble Delay

Sends the response body in chunks over a period of time:

```json
{
  "response": {
    "delay": {"type": "ChunkedDribble", "totalDurationMs": 5000, "chunkCount": 10}
  }
}
```

## Fault Injection

Simulate various failure modes:

### Empty Response

Returns a response with no body:

```json
{
  "response": {
    "fault": "EMPTY_RESPONSE"
  }
}
```

### Malformed Response

Returns a response with corrupted data:

```json
{
  "response": {
    "fault": "MALFORMED_RESPONSE"
  }
}
```

### Connection Reset

Abruptly closes the connection:

```json
{
  "response": {
    "fault": "CONNECTION_RESET"
  }
}
```

### Random Data

Returns random bytes as the response body:

```json
{
  "response": {
    "fault": {"RANDOM_DATA": {"length": 1024}}
  }
}
```

## Response Headers

Headers are specified as a map of header name to array of values:

```json
{
  "response": {
    "status": 200,
    "headers": {
      "Content-Type": ["application/json"],
      "X-Request-Id": ["abc-123"],
      "Set-Cookie": ["session=xyz; Path=/", "theme=dark"]
    }
  }
}
```

## Proxy Mode

Per-stub proxying (`proxyBaseUrl`) is **not implemented yet** — stubs that set
it are rejected with `422 Unprocessable Entity` rather than silently ignored.

To forward unmatched requests to a real backend, use
[recording mode](../recording-playback.md): while a recording session is
active, unmatched requests are proxied to the target URL and the responses are
captured as stubs.
