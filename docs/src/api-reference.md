# Admin API Reference

The MockPilot admin API runs on a separate port (default 8081). All endpoints accept and return JSON.

## Authentication

By default the admin API is **unauthenticated** and bound to `127.0.0.1`. If you
start MockPilot with an admin API key (`--admin-api-key` / `MOCKPILOT_ADMIN_API_KEY`),
every request except `GET /health` and `GET /version` must include it:

```
X-API-Key: <key>
# or
Authorization: Bearer <key>
```

Missing/incorrect keys return `401 Unauthorized`. See [Security](security.md).

## Common status codes & limits

| Code | Meaning |
|------|---------|
| `401 Unauthorized` | Admin API key required/incorrect |
| `413 Payload Too Large` | Request body over the limit (admin 16 MiB, mock 10 MiB) |
| `422 Unprocessable Entity` | Batch over 1000 items, or a stub using an unimplemented pattern/response feature |
| `404 Not Found` | No matching stub / unknown id |

## Stubs

### List All Stubs

```
GET /stubs
```

Response:

```json
{
  "stubs": [
    {
      "id": "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
      "name": "Get users",
      "priority": 5,
      "request": {
        "method": "GET",
        "url": {"type": "UrlPath", "value": "/api/users"}
      },
      "response": {
        "status": 200,
        "body": {"type": "Json", "value": []}
      },
      "persistent": true,
      "hitCount": 3,
      "createdAt": "2025-01-15T10:30:00Z",
      "updatedAt": "2025-01-15T10:30:00Z"
    }
  ],
  "total": 1
}
```

### Create a Stub

```
POST /stubs
Content-Type: application/json
```

Request body:

```json
{
  "request": {
    "method": "GET",
    "url": {"type": "UrlPath", "value": "/api/users"}
  },
  "response": {
    "status": 200,
    "headers": {"Content-Type": ["application/json"]},
    "body": {"type": "Json", "value": [{"id": 1, "name": "Alice"}]}
  }
}
```

Response: `201 Created` with the full stub object (including generated `id`).

### Get a Stub

```
GET /stubs/{id}
```

Response: `200 OK` with the stub object, or `404 Not Found`.

### Update a Stub

```
PUT /stubs/{id}
Content-Type: application/json
```

Request body: Full stub object. The `id`, `createdAt`, and `hitCount` fields are preserved from the existing stub.

Response: `200 OK` with the updated stub.

### Delete a Stub

```
DELETE /stubs/{id}
```

Response: `204 No Content`, or `404 Not Found`.

### Batch Create Stubs

```
POST /stubs/batch
Content-Type: application/json
```

Request body:

```json
{
  "stubs": [
    {
      "request": { "method": "GET", "url": {"type": "UrlPath", "value": "/api/a"} },
      "response": { "status": 200 }
    },
    {
      "request": { "method": "GET", "url": {"type": "UrlPath", "value": "/api/b"} },
      "response": { "status": 200 }
    }
  ]
}
```

Response: `201 Created` with `{"stubs": [...], "total": 2}`.

### Batch Delete Stubs

```
POST /stubs/batch/delete
Content-Type: application/json
```

Request body:

```json
{
  "ids": [
    "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
    "b2c3d4e5-f6a7-8901-bcde-f12345678901"
  ]
}
```

Response: `200 OK` with `{"deleted": 2}`.

## Request Journal

### Get Journal Entries

```
GET /journal
```

Returns a newest-first page of recorded request and response pairs in `{events, total}`. The optional `limit` defaults to 50 and is capped at 1,000. The optional `offset` defaults to zero.

### Get journal summaries

```
GET /journal/summary?limit=50&offset=0
```

The [monitoring UI](monitoring.md) uses this endpoint with the same pagination and authentication as the full journal. Each event retains its ID, timestamp, stub ID, match flag, duration, method, path and available status. The endpoint removes query strings, headers, bodies and detailed match scores. Only fixed classification markers for recording proxies and response failures can appear in the summary match result. Retrieve the full event by ID to inspect the original data.

### Clear the Journal

```
DELETE /journal
```

Response: `204 No Content`.

### Count Journal Entries

```
GET /journal/count
```

Response:

```json
{"count": 42}
```

### Get a Journal Entry

```
GET /journal/{id}
```

Response: `200 OK` with the journal event, or `404 Not Found`.

### Compare one request with current stubs

```
GET /journal/{id}/near-misses
```

Returns `closestStubs` with up to three current HTTP patterns ordered by increasing match distance. Each entry contains `stubId`, `stubName`, `distance` and `matchResult`. The matcher uses `sub_results`, `field_name` and `is_exact` inside the result. Comparisons use request patterns only. The API returns an empty list for a match or WebSocket entry and HTTP 404 for a missing event.

### Get Near-Misses

```
GET /near-misses
```

Returns unmatched requests with the closest matching stubs and distance scores.

## Scenarios

### List All Scenarios

```
GET /scenarios
```

Response: Array of scenario objects with current state.

### Reset All Scenarios

```
POST /scenarios/reset
```

Resets all scenarios to the "Started" state. Response: `200 OK`.

### Reset a Specific Scenario

```
POST /scenarios/{name}/reset
```

Response: `200 OK`, or `404 Not Found`.

## Recording

### Start Recording

```
POST /recording/start
Content-Type: application/json
```

Request body:

```json
{
  "targetUrl": "https://api.example.com"
}
```

Response: `200 OK` with recording state.

### Stop Recording

```
POST /recording/stop
```

Response: `200 OK` with final recording state.

### Get Recording Status

```
GET /recording/status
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

## Contracts

### Create a Contract

```
POST /contracts
Content-Type: application/json
```

Request body: Contract object with name and interactions.

Response: `201 Created` with the contract including generated `id`.

### List Contracts

```
GET /contracts
```

Response: Array of contract objects.

### Get a Contract

```
GET /contracts/{id}
```

Response: `200 OK` with the contract, or `404 Not Found`.

### Validate a Contract

```
POST /contracts/{id}/validate
```

Response: `200 OK` with a drift report:

```json
{
  "contractId": "...",
  "status": "noDrift",
  "drifts": [],
  "checkedAt": "2025-01-15T11:00:00Z"
}
```

### Delete a Contract

```
DELETE /contracts/{id}
```

Response: `204 No Content`.

## SSE Stubs

### List SSE Stubs

```
GET /sse/stubs
```

### Create SSE Stub

```
POST /sse/stubs
Content-Type: application/json
```

### Get SSE Stub

```
GET /sse/stubs/{id}
```

### Delete SSE Stub

```
DELETE /sse/stubs/{id}
```

## WebSocket Stubs

### List WebSocket Stubs

```
GET /websocket/stubs
```

### Create WebSocket Stub

```
POST /websocket/stubs
Content-Type: application/json
```

### Delete WebSocket Stub

```
DELETE /websocket/stubs/{id}
```

## GraphQL Stubs

### List GraphQL Stubs

```
GET /graphql/stubs
```

### Create GraphQL Stub

```
POST /graphql/stubs
Content-Type: application/json
```

### Delete GraphQL Stub

```
DELETE /graphql/stubs/{id}
```

## OpenAPI Import

### Import OpenAPI Spec

```
POST /openapi/import
Content-Type: application/json
```

Request body:

```json
{
  "spec": "... OpenAPI JSON or YAML string ..."
}
```

Response: `200 OK` with generated stubs.

## System

### Health Check

```
GET /health
```

Response:

```json
{"status": "ok"}
```

### Server Version

```
GET /version
```

Response:

```json
{"version": "0.1.0"}
```

### Reset All State

```
POST /reset?confirm=true
```

Deletes all stubs (including WebSocket/SSE/gRPC/GraphQL stubs), contracts
and journal entries. Retains scenario definitions and resets their current
state to `Started`. Stops recording, clears its session filters, redaction
overrides, capture count and deduplication history, and terminates existing
mock WebSocket and SSE sessions.

Within one MockPilot server instance, reset waits for already admitted mock
requests (including delayed responses and recording proxies) to finish their
writes. Later requests enter after reset; those requests can create new
journal entries or new stubs. Bytes already sent to a client cannot be
recalled. An admitted mutation completes even if its client disconnects.
SQLite and PostgreSQL perform the store reset in one transaction. A statement
failure returns `500 Internal Server Error` and preserves stored data, the
router and recording/session state so the operation can be retried. An
indeterminate database commit caused by a lost connection is not covered by
the statement-rollback guarantee; reconnect/restart and inspect before retrying.

Use one server instance per backing database for this isolation guarantee.
Independent instances or direct storage writers are not coordinated with the
in-memory router or streaming sessions. Reset latency includes admitted
response delays, configured proxy timeouts and database lock waits.

The `confirm=true` query parameter is required — this endpoint is destructive,
and calling it without confirmation returns `400 Bad Request` with an error
body instead of resetting anything.

Response: `200 OK`.

## WebSocket Event Bus

### Connect to Event Stream

```
GET /ws
```

Upgrade to WebSocket connection. Receives real-time events as JSON:

```json
{"type": "stub_created", "data": {"id": "...", "name": "..."}}
{"type": "stub_updated", "data": {"id": "..."}}
{"type": "stub_deleted", "data": {"id": "..."}}
```
