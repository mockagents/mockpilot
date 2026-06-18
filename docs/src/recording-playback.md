# Recording and Playback

MockPilot can record real API interactions and automatically convert them into stubs. This is useful for creating mocks from existing APIs, capturing test baselines, or migrating from a live service to a mock.

## How Recording Works

1. You start a recording session, specifying the target API URL
2. MockPilot proxies requests to the real API and captures the interactions
3. Each interaction is processed with smart features (dedup, sanitization)
4. Stubs are auto-generated from the recorded interactions

## Starting a Recording Session

```bash
curl -X POST http://localhost:8081/recording/start \
  -H "Content-Type: application/json" \
  -d '{
    "targetUrl": "https://api.example.com",
    "urlFilters": ["/api/"],
    "sensitiveHeaders": ["X-Session-Token"]
  }'
```

- `targetUrl` (required) — the real API to proxy to. It is **validated to prevent SSRF**: only `http`/`https` URLs are accepted, and loopback / link-local / private / unspecified hosts (e.g. `127.0.0.1`, `localhost`, `169.254.169.254`, `10.0.0.0/8`, `[::1]`) are rejected with `400`.
- `urlFilters` (optional) — only proxy/record requests whose path contains one of these substrings.
- `sensitiveHeaders` (optional) — **additional** headers to redact for this session, on top of the configured defaults. They are cleared automatically when recording stops.

Response:

```json
{
  "active": true,
  "targetUrl": "https://api.example.com",
  "startedAt": "2025-01-15T10:30:00Z",
  "interactionsCaptured": 0,
  "urlFilters": []
}
```

## Stopping a Recording Session

```bash
curl -X POST http://localhost:8081/recording/stop
```

## Checking Recording Status

```bash
curl http://localhost:8081/recording/status
```

Response:

```json
{
  "active": true,
  "targetUrl": "https://api.example.com",
  "startedAt": "2025-01-15T10:30:00Z",
  "interactionsCaptured": 15,
  "urlFilters": []
}
```

## Smart Recording Features

MockPilot's recording engine includes several smart features that WireMock lacks:

### Auto-Deduplication

When `auto_deduplicate` is enabled (the default), MockPilot tracks a signature for each recorded interaction based on method + URL path + body hash. Duplicate interactions are automatically skipped, so you get one clean stub per unique request pattern.

### Sensitive Header Filtering

Headers listed in the `sensitive_headers` configuration are automatically removed from generated stubs. By default, these headers are filtered:

- `Authorization`
- `X-API-Key`
- `Cookie`

This prevents credentials from being captured in stub definitions. You can add
more headers for a single session via the `sensitiveHeaders` field on
`POST /recording/start` (cleared when the session stops), or change the defaults
in configuration.

### SSRF Protection & Timeouts

The recording proxy only forwards to `http`/`https` targets and rejects internal
addresses (loopback, link-local, private, IPv4-mapped IPv6) to prevent the proxy
from being used to reach internal services. The proxy HTTP client also has
connect/request timeouts (`proxy_connect_timeout_secs` / `proxy_timeout_secs`,
default 5s/30s) so an unreachable or hanging target can't block requests
indefinitely.

### Volatile Header Removal

Common headers that vary between requests are automatically excluded from stub matching patterns:

- `Date`
- `User-Agent`
- `Accept-Encoding`
- `Connection`
- `Host`
- `Content-Length`
- `X-Request-Id`
- `X-Correlation-Id`
- `Traceparent`
- `X-Forwarded-For`
- `X-Forwarded-Proto`

Similarly, volatile response headers are excluded:

- `Date`
- `Server`
- `X-Request-Id`
- `X-Correlation-Id`
- `Transfer-Encoding`
- `Connection`
- `Keep-Alive`

### JSON Body Auto-Matching

When a recorded request has a JSON body, MockPilot automatically creates an `EqualToJson` pattern with `ignore_extra_elements: true` instead of a literal string match. This makes the generated stubs more flexible.

### Clean Naming

Generated stubs are automatically named based on the HTTP method and URL path:

```
Recorded: GET /api/users
Recorded: POST /api/orders
```

## Configuration

Recording behavior is configured in `mockpilot.toml`:

```toml
[recording]
sensitive_headers = ["Authorization", "X-API-Key", "Cookie"]
auto_deduplicate = true
```

Or via the `RecordingConfig` in code:

```rust
RecordingConfig {
    sensitive_headers: vec![
        "Authorization".to_string(),
        "X-API-Key".to_string(),
        "Cookie".to_string(),
    ],
    auto_deduplicate: true,
}
```
