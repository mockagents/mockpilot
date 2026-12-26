# OpenAPI Import

MockPilot can automatically generate stubs from OpenAPI 3.0 and 3.1 specifications. This lets you set up a complete mock server in seconds from your API spec.

## How It Works

1. You provide an OpenAPI spec (JSON or YAML)
2. MockPilot parses all paths, methods, and response schemas
3. For each endpoint/method/status combination, a stub is generated
4. Response bodies are populated with realistic fake data based on schema types

## Import via Admin API

```bash
curl -X POST http://localhost:8081/openapi/import \
  -H "Content-Type: application/json" \
  -d '{
    "spec": "... your OpenAPI JSON or YAML spec here ..."
  }'
```

Or import from a file:

```bash
curl -X POST http://localhost:8081/openapi/import \
  -H "Content-Type: application/json" \
  -d "{\"spec\": $(cat openapi.json | jq -Rs .)}"
```

Response:

```json
{
  "stubs": [
    {
      "id": "...",
      "name": "GET /api/users -> 200",
      "request": { "..." : "..." },
      "response": { "..." : "..." }
    }
  ],
  "total": 12
}
```

## Import via CLI

```bash
mockpilot import openapi.yaml
mockpilot import openapi.json
```

The CLI sends the spec to the admin API, which parses it and creates stubs.

## Import via Web UI

1. Open the MockPilot dashboard at `http://localhost:8081/__admin/ui`
2. Navigate to the OpenAPI Importer page
3. Either drag-and-drop your spec file or paste the spec content
4. Preview the generated stubs
5. Click Import to create all stubs

## Supported Features

### Spec Formats

- OpenAPI 3.0.x (JSON and YAML)
- OpenAPI 3.1.x (JSON and YAML)

### Schema Types

The generator produces realistic fake data for all JSON Schema types:

| Schema Type | Format | Example Output |
|-------------|--------|----------------|
| `string` | (none) | `"lorem ipsum"` |
| `string` | `email` | `"alice@example.com"` |
| `string` | `uuid` | `"550e8400-e29b-41d4-..."` |
| `string` | `date-time` | `"2025-01-15T10:30:00Z"` |
| `string` | `date` | `"2025-01-15"` |
| `string` | `ipv4` | `"192.168.1.42"` |
| `string` | `uri` | `"https://example.com"` |
| `integer` | (none) | `42` |
| `number` | (none) | `3.14` |
| `boolean` | (none) | `true` |
| `array` | (none) | `[...]` (with items from item schema) |
| `object` | (none) | `{...}` (with properties from schema) |

### Advanced Features

- **$ref resolution**: Follows `$ref` pointers to resolve schema definitions
- **Enum support**: Picks the first enum value when a field has an `enum` constraint
- **Nested objects**: Recursively generates data for nested object schemas
- **Array items**: Generates 1-3 items based on the `items` schema
- **Multiple responses**: Creates separate stubs for different status codes (200, 201, 404, etc.)
- **Path parameters**: Uses URL path templates (e.g., `/users/{id}`)

## Example

Given this OpenAPI spec:

```yaml
openapi: "3.0.0"
info:
  title: User API
  version: "1.0"
paths:
  /api/users:
    get:
      summary: List users
      responses:
        "200":
          description: Success
          content:
            application/json:
              schema:
                type: array
                items:
                  $ref: "#/components/schemas/User"
    post:
      summary: Create user
      responses:
        "201":
          description: Created
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/User"
  /api/users/{id}:
    get:
      summary: Get user by ID
      parameters:
        - name: id
          in: path
          required: true
          schema:
            type: string
      responses:
        "200":
          description: Success
          content:
            application/json:
              schema:
                $ref: "#/components/schemas/User"
        "404":
          description: Not found
components:
  schemas:
    User:
      type: object
      properties:
        id:
          type: string
          format: uuid
        name:
          type: string
        email:
          type: string
          format: email
        age:
          type: integer
```

MockPilot generates stubs like:

- **GET /api/users -> 200** with a JSON array of User objects containing realistic fake data
- **POST /api/users -> 201** with a single User object
- **GET /api/users/{id} -> 200** with a single User object
- **GET /api/users/{id} -> 404** with an empty response

Each User object would contain generated data like:

```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "name": "Alice Johnson",
  "email": "alice.johnson@example.com",
  "age": 28
}
```

## Path parameters

Imported paths such as `/users/{id}` use template matching, so a request to `/users/42` matches the generated stub. Multiple whole-segment parameters, such as `/users/{id}/posts/{postId}`, are supported. Static paths stay exact matches, and extra path segments do not match.

This establishes path routing only. Import does not yet enforce parameter schemas or generate query/header match constraints. OpenAPI schema constraints and composite forms also need further conformance work; review generated stubs before relying on strict contract validation.
