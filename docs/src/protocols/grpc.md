# gRPC Protocol

MockPilot supports gRPC mocking using JSON encoding (gRPC+JSON). This lets you mock gRPC services without needing protobuf compilation or reflection services. Requests and responses are plain JSON.

## How It Works

gRPC uses HTTP/2 with POST requests to `/{service}/{method}`. MockPilot matches on the service name and method name, and optionally on the JSON request body. Responses are returned as JSON.

**Note**: MockPilot supports gRPC+JSON encoding only, not binary protobuf. This is sufficient for most testing scenarios and avoids the complexity of proto compilation.

## Creating a gRPC Stub

```bash
curl -X POST http://localhost:8081/graphql/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "name": "GetUser gRPC stub",
    "service": "mypackage.UserService",
    "method": "GetUser",
    "requestMatch": {
      "type": "EqualToJson",
      "value": {
        "json": {"id": "123"},
        "ignore_extra_elements": true,
        "ignore_array_order": false
      }
    },
    "responseJson": {
      "id": "123",
      "name": "Alice",
      "email": "alice@example.com"
    },
    "grpcStatus": 0,
    "delayMs": 50
  }'
```

## gRPC Stub Fields

| Field | Type | Required | Default | Description |
|-------|------|----------|---------|-------------|
| `name` | string | No | null | Human-readable name |
| `service` | string | Yes | -- | Fully qualified service name (e.g., `mypackage.UserService`) |
| `method` | string | Yes | -- | Method name (e.g., `GetUser`) |
| `requestMatch` | StringPattern | No | null | Pattern to match the JSON request body |
| `responseJson` | object | Yes | -- | JSON response body |
| `grpcStatus` | integer | No | 0 | gRPC status code (0=OK, 5=NOT_FOUND, etc.) |
| `delayMs` | integer | No | null | Delay in milliseconds before responding |

## gRPC Status Codes

| Code | Name | Description |
|------|------|-------------|
| 0 | OK | Success |
| 1 | CANCELLED | Operation cancelled |
| 2 | UNKNOWN | Unknown error |
| 3 | INVALID_ARGUMENT | Invalid request |
| 4 | DEADLINE_EXCEEDED | Timeout |
| 5 | NOT_FOUND | Resource not found |
| 6 | ALREADY_EXISTS | Resource already exists |
| 7 | PERMISSION_DENIED | Insufficient permissions |
| 13 | INTERNAL | Internal server error |
| 14 | UNAVAILABLE | Service unavailable |
| 16 | UNAUTHENTICATED | Not authenticated |

## Method Path

The full gRPC method path is constructed as `/{service}/{method}`. For example:

- Service: `mypackage.UserService`
- Method: `GetUser`
- Full path: `/mypackage.UserService/GetUser`

## Request Matching

When `requestMatch` is provided, the incoming JSON request body is matched against the pattern. If omitted, the stub matches any request to that service/method.

You can use any of MockPilot's 15 pattern types:

```json
{
  "requestMatch": {
    "type": "MatchesJsonPath",
    "value": "$.id"
  }
}
```

## Simulating Errors

Return a gRPC error with a non-zero status code:

```bash
curl -X POST http://localhost:8081/graphql/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "service": "mypackage.UserService",
    "method": "GetUser",
    "requestMatch": {
      "type": "EqualToJson",
      "value": {
        "json": {"id": "999"},
        "ignore_extra_elements": true,
        "ignore_array_order": false
      }
    },
    "responseJson": {"message": "User not found"},
    "grpcStatus": 5
  }'
```

## Example: Multiple Methods

Mock a complete gRPC service:

```bash
# GetUser
curl -X POST http://localhost:8081/graphql/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "service": "mypackage.UserService",
    "method": "GetUser",
    "responseJson": {"id": "1", "name": "Alice"},
    "grpcStatus": 0
  }'

# CreateUser
curl -X POST http://localhost:8081/graphql/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "service": "mypackage.UserService",
    "method": "CreateUser",
    "responseJson": {"id": "2", "name": "Bob", "created": true},
    "grpcStatus": 0
  }'

# ListUsers
curl -X POST http://localhost:8081/graphql/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "service": "mypackage.UserService",
    "method": "ListUsers",
    "responseJson": {
      "users": [
        {"id": "1", "name": "Alice"},
        {"id": "2", "name": "Bob"}
      ]
    },
    "grpcStatus": 0
  }'
```
