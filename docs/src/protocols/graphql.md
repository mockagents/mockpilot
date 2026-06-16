# GraphQL Protocol

MockPilot supports GraphQL mocking by matching on operation type (query/mutation/subscription), operation name, and variables. Responses use the standard MockPilot `ResponseDefinition` format.

## Concepts

A GraphQL stub matches incoming GraphQL requests based on:

- **Operation type** (optional): QUERY, MUTATION, or SUBSCRIPTION
- **Operation name** (optional): The named operation in the GraphQL query
- **Variable patterns** (optional): Patterns to match against query variables

## Creating a GraphQL Stub

```bash
curl -X POST http://localhost:8081/graphql/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "name": "GetUser query",
    "operationType": "QUERY",
    "operationName": {"type": "EqualTo", "value": "GetUser"},
    "variablePatterns": {
      "id": {"type": "EqualTo", "value": "123"}
    },
    "response": {
      "status": 200,
      "headers": {
        "Content-Type": ["application/json"]
      },
      "body": {
        "type": "Json",
        "value": {
          "data": {
            "user": {
              "id": "123",
              "name": "Alice",
              "email": "alice@example.com"
            }
          }
        }
      }
    }
  }'
```

## GraphQL Stub Fields

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `name` | string | No | Human-readable name |
| `operationType` | string | No | `QUERY`, `MUTATION`, or `SUBSCRIPTION` |
| `operationName` | StringPattern | No | Pattern to match the operation name |
| `variablePatterns` | map | No | Map of variable name to StringPattern |
| `response` | ResponseDefinition | Yes | Response to return |

## Operation Types

```json
{"operationType": "QUERY"}
{"operationType": "MUTATION"}
{"operationType": "SUBSCRIPTION"}
```

If `operationType` is omitted, the stub matches any operation type.

## Matching Operation Names

The `operationName` field accepts any `StringPattern`, giving you full flexibility:

```json
// Exact match
{"operationName": {"type": "EqualTo", "value": "GetUser"}}

// Regex match
{"operationName": {"type": "Matches", "value": "^Get.*"}}

// Case-insensitive match
{"operationName": {"type": "EqualToIgnoreCase", "value": "getuser"}}
```

## Matching Variables

Variable patterns match against the `variables` field of the GraphQL request body:

```json
{
  "variablePatterns": {
    "id": {"type": "EqualTo", "value": "123"},
    "includeEmail": {"type": "EqualTo", "value": "true"}
  }
}
```

## Example: Mocking Queries and Mutations

### Query

```bash
curl -X POST http://localhost:8081/graphql/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "name": "ListUsers query",
    "operationType": "QUERY",
    "operationName": {"type": "EqualTo", "value": "ListUsers"},
    "response": {
      "status": 200,
      "body": {
        "type": "Json",
        "value": {
          "data": {
            "users": [
              {"id": "1", "name": "Alice"},
              {"id": "2", "name": "Bob"}
            ]
          }
        }
      }
    }
  }'
```

### Mutation

```bash
curl -X POST http://localhost:8081/graphql/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "name": "CreateUser mutation",
    "operationType": "MUTATION",
    "operationName": {"type": "EqualTo", "value": "CreateUser"},
    "response": {
      "status": 200,
      "body": {
        "type": "Json",
        "value": {
          "data": {
            "createUser": {
              "id": "3",
              "name": "Charlie",
              "success": true
            }
          }
        }
      }
    }
  }'
```

### Error Response

```bash
curl -X POST http://localhost:8081/graphql/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "name": "GetUser not found",
    "operationType": "QUERY",
    "operationName": {"type": "EqualTo", "value": "GetUser"},
    "variablePatterns": {
      "id": {"type": "EqualTo", "value": "999"}
    },
    "response": {
      "status": 200,
      "body": {
        "type": "Json",
        "value": {
          "data": null,
          "errors": [
            {
              "message": "User not found",
              "locations": [{"line": 1, "column": 1}],
              "path": ["user"]
            }
          ]
        }
      }
    }
  }'
```

## Admin API

### List GraphQL Stubs

```bash
curl http://localhost:8081/graphql/stubs
```

### Create a GraphQL Stub

```bash
curl -X POST http://localhost:8081/graphql/stubs \
  -H "Content-Type: application/json" \
  -d '{ ... }'
```

### Delete a GraphQL Stub

```bash
curl -X DELETE http://localhost:8081/graphql/stubs/{id}
```

## Testing with curl

Send a GraphQL request to the mock port:

```bash
curl -X POST http://localhost:8080/graphql \
  -H "Content-Type: application/json" \
  -d '{
    "query": "query GetUser($id: ID!) { user(id: $id) { id name email } }",
    "operationName": "GetUser",
    "variables": {"id": "123"}
  }'
```

Response:

```json
{
  "data": {
    "user": {
      "id": "123",
      "name": "Alice",
      "email": "alice@example.com"
    }
  }
}
```
