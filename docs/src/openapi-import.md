# OpenAPI Import

MockPilot generates HTTP stubs from a supported subset of OpenAPI 3.0 specifications. Review the generated definitions before relying on them for strict contract validation; full OpenAPI 3.1 conformance remains unqualified.

## How It Works

1. You provide an OpenAPI spec (JSON or YAML)
2. MockPilot parses GET, POST, PUT, DELETE and PATCH operations and supported response schemas
3. One response is selected for each operation and a stub is generated
4. Response bodies are populated with realistic fake data based on schema types

## Import via Admin API

```bash
curl -X POST http://localhost:8081/openapi/import \
  -H "Content-Type: application/json" \
  -d '{
    "spec": "... your OpenAPI JSON or YAML spec here ..."
  }'
```

Or import a file with `jq` installed. Save your specification as `openapi.yaml` (for example, the document below), then wrap its content in the API's `spec` string field:

```bash
jq -n --rawfile spec openapi.yaml '{spec: $spec}' | \
  curl --fail --silent --show-error \
    -H "Content-Type: application/json" \
    --data-binary @- \
    http://127.0.0.1:8081/openapi/import
```

Use `openapi.json` in the same command for a JSON specification. If you configured an admin API key, include its authentication header as described in [Security](security.md).

A successful import returns HTTP `201` and the generated stubs. Abbreviated response:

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
  "stubs_created": 12
}
```

## Importing existing stub files

```bash
mockpilot import stubs.json
```

The `mockpilot import` command accepts MockPilot stub mappings, individually or as an array, in JSON or YAML. It sends them to `/stubs/batch`; it does not translate OpenAPI documents. Use `/openapi/import` above for a specification.

## Import via Web UI

1. Open the MockPilot dashboard at `http://localhost:8081/__admin/ui`
2. Navigate to the OpenAPI Importer page
3. Supply the spec content
4. Click Import to create the generated stubs; a separate dry-run preview is not yet available

## Supported Features

### Spec Formats

- OpenAPI 3.0.x (JSON and YAML)
- Some OpenAPI 3.1 documents may parse, but 3.1 schema semantics are not qualified

### Schema Types

The response generator supports these basic schema types. Generated values do not yet enforce every schema constraint:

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
- **Enum support**: Picks one declared string enum value for generated response fields
- **Nested objects**: Recursively generates data for nested object schemas
- **Array items**: Generates 2-3 items based on the `items` schema
- **Response selection**: Prefers 200, 201, 202 or 204, then a default or first declared response; it does not generate every status variant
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

Path template routing does not yet enforce path-parameter schemas. Cookie parameters and request-body schema validation also remain outside this import slice.

## Query and header parameters

The importer combines path-level and operation-level parameters. An operation overrides the inherited parameter with the same location/name; header names are case insensitive. Required parameters must be present. Optional parameters may be absent, but supplied values must match their supported constraints. Query values are decoded before matching, including `%20` and `+` as spaces. Empty query values require `allowEmptyValue: true` and must still satisfy the schema.

| Parameter schema | Imported checks |
| --- | --- |
| `string` | Enum, regex `pattern`, Unicode character `minLength`/`maxLength` |
| `integer` | Signed decimal integer text and optional enum of canonical decimal values |
| `boolean` | Lowercase `true`/`false` and optional enum |

Query parameters use scalar `form` serialization; headers use scalar `simple` serialization. Parameter and schema references may point to local `#/components/parameters/` and `#/components/schemas/` entries. Reserved `Accept`, `Content-Type` and `Authorization` header parameters are ignored according to the OpenAPI parameter contract.

Schema `format` values such as `uuid`, `date-time` and `int32` remain annotations for request matching: this slice does not validate their formats or ranges. Parameter examples/defaults do not become equality constraints. Numeric ranges/multiples, `number`, arrays, objects, composed/nullable schemas, content serialization and non-form query serialization are explicitly rejected.

Regex constraints use Rust regex semantics, not complete OpenAPI ECMA-262 semantics. For example, `\d` matches Unicode decimal digits in Rust; use `[0-9]` when ASCII digits are required. Unsupported syntax such as look-around/backreferences is rejected. Passing import validation does not establish ECMA-262 equivalence; full regex/schema conformance remains in PLAN-18.

Invalid or unsupported parameter definitions fail the entire HTTP import with status 400 before any generated stub is stored or indexed. This includes missing/cyclic parameter references, duplicate declarations within one level and invalid regexes. Malformed HTTP header names are also rejected.

Strict HTTP and library imports reject the whole document when a supported operation has no response, the selected response reference or top-level JSON response schema reference cannot be resolved, or a path-item reference is encountered (path-item references are not supported). Local response and top-level schema reference chains are resolved with cycle detection. The public library's best-effort `StubGenerator::generate` remains available; callers requiring rejection should use `try_generate` or `import_from_string`.

These checks cover the generated operation subset, not full OpenAPI validation: unselected responses, nested response schema constraints, unsupported HTTP methods, and path-parameter schemas are not fully validated. SQLite and PostgreSQL batch writes use transactions; router publication follows a successful batch. Crash/cancellation recovery and concurrent mutation ordering are separate qualification work.
