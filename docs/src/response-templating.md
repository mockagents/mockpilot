# Response Templating

MockPilot includes a powerful template engine based on Handlebars that lets you create dynamic responses. Templates can reference request data, generate random values, perform arithmetic, and produce realistic fake data.

## Enabling Templating

To use templating in a response, set the body type to `Template`:

```json
{
  "request": {
    "method": "GET",
    "url": {"type": "UrlPath", "value": "/api/echo"}
  },
  "response": {
    "status": 200,
    "body": {
      "type": "Template",
      "value": "You requested: {{request.path}} via {{request.method}}"
    }
  }
}
```

## Request Context Variables

Inside templates, you have access to the full incoming request:

| Variable | Description | Example Value |
|----------|-------------|---------------|
| `{{request.url}}` | Full URL with query string | `/api/users/123?format=json` |
| `{{request.path}}` | URL path without query string | `/api/users/123` |
| `{{request.method}}` | HTTP method | `GET` |
| `{{request.body}}` | Raw request body string | `{"name":"John"}` |
| `{{request.bodyJson}}` | Parsed JSON body (if valid JSON) | (object) |
| `{{request.headers.X-Request-Id}}` | Header value by name | `abc-123` |
| `{{request.query.page}}` | Query parameter by name | `1` |

### Example: Echo Request Details

```json
{
  "response": {
    "status": 200,
    "body": {
      "type": "Template",
      "value": "{\n  \"method\": \"{{request.method}}\",\n  \"path\": \"{{request.path}}\",\n  \"requestId\": \"{{request.headers.x-request-id}}\"\n}"
    }
  }
}
```

## Custom Helpers

MockPilot provides 9 custom Handlebars helpers:

### now

Returns the current ISO 8601 timestamp. Supports custom format strings.

```
{{now}}
// Output: 2025-01-15T10:30:00.000+00:00

{{now format="%Y-%m-%d"}}
// Output: 2025-01-15

{{now format="%H:%M:%S"}}
// Output: 10:30:00
```

### randomValue

Generates random strings of various types.

```
{{randomValue length=10 type="ALPHANUMERIC"}}
// Output: aB3xK9mN2p

{{randomValue length=8 type="ALPHABETIC"}}
// Output: kLmNpQrS

{{randomValue length=6 type="NUMERIC"}}
// Output: 384729

{{randomValue type="UUID"}}
// Output: 550e8400-e29b-41d4-a716-446655440000

{{randomValue length=16 type="HEX"}}
// Output: 3a7f2b9c1d4e5f08
```

Supported types:
- `ALPHANUMERIC` (default) -- letters and digits
- `ALPHABETIC` -- letters only
- `NUMERIC` -- digits only
- `UUID` -- random UUID v4 (length parameter ignored)
- `HEX` -- hexadecimal characters

### faker

Generates realistic fake data using the `fake` crate. Supports 20+ data types.

```
{{faker "name"}}          // Output: Alice Johnson
{{faker "firstName"}}     // Output: Alice
{{faker "lastName"}}      // Output: Johnson
{{faker "email"}}         // Output: alice.johnson@example.com
{{faker "phone"}}         // Output: (555) 123-4567
{{faker "address"}}       // Output: 123 Main St, Springfield, Illinois
{{faker "city"}}          // Output: Portland
{{faker "state"}}         // Output: California
{{faker "country"}}       // Output: United States
{{faker "zipcode"}}       // Output: 97201
{{faker "company"}}       // Output: Acme Corp
{{faker "uuid"}}          // Output: 550e8400-e29b-41d4-a716-446655440000
{{faker "ipv4"}}          // Output: 192.168.1.42
{{faker "ipv6"}}          // Output: 2001:db8::1
{{faker "url"}}           // Output: https://example.com
{{faker "username"}}      // Output: alice_j42
{{faker "paragraph"}}     // Output: (3-5 sentences of lorem text)
{{faker "sentence"}}      // Output: (5-10 words of lorem text)
{{faker "word"}}          // Output: lorem
{{faker "number"}}        // Output: 4271
{{faker "boolean"}}       // Output: true
{{faker "date"}}          // Output: 2025-01-15
{{faker "datetime"}}      // Output: 2025-01-15T10:30:00+00:00
```

### jsonPath

Extracts a value from a JSON string using JSONPath expressions.

```
{{jsonPath request.body "$.name"}}
// Input body: {"name": "John", "age": 30}
// Output: John

{{jsonPath request.body "$.items[0].id"}}
// Input body: {"items": [{"id": 1}, {"id": 2}]}
// Output: 1

{{jsonPath request.body "$.address.city"}}
// Input body: {"address": {"city": "Portland"}}
// Output: Portland
```

### math

Performs basic arithmetic operations.

```
{{math 10 "+" 5}}    // Output: 15
{{math 10 "-" 3}}    // Output: 7
{{math 4 "*" 5}}     // Output: 20
{{math 20 "/" 4}}     // Output: 5
{{math 17 "%" 5}}    // Output: 2
```

Operators: `+`, `-`, `*`, `/`, `%`

Division by zero returns 0. Results that are whole numbers are displayed as integers.

### trim

Removes leading and trailing whitespace from a string.

```
{{trim "  hello world  "}}
// Output: hello world
```

### base64

Base64-encodes a string.

```
{{base64 "Hello, World!"}}
// Output: SGVsbG8sIFdvcmxkIQ==
```

### urlEncode

URL-encodes a string (percent-encoding).

```
{{urlEncode "hello world"}}
// Output: hello+world

{{urlEncode "key=value&foo=bar"}}
// Output: key%3Dvalue%26foo%3Dbar
```

### size

Returns the length of an array, object, or string.

```
{{size request.headers}}
// Output: 3 (number of headers)
```

## Built-in Handlebars Features

In addition to custom helpers, you can use all standard Handlebars features:

### Conditionals

```
{{#if request.body}}
  Body present: {{request.body}}
{{else}}
  No body in request
{{/if}}
```

### Iteration

```
{
  "headers": {
    {{#each request.headers}}
    "{{@key}}": "{{this}}"{{#unless @last}},{{/unless}}
    {{/each}}
  }
}
```

## Complete Template Example

Here is a full stub using multiple template features to generate a realistic API response:

```bash
curl -X POST http://localhost:8081/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "request": {
      "method": "POST",
      "url": {"type": "UrlPath", "value": "/api/users"}
    },
    "response": {
      "status": 201,
      "headers": {
        "Content-Type": ["application/json"]
      },
      "body": {
        "type": "Template",
        "value": "{\n  \"id\": \"{{randomValue type=UUID}}\",\n  \"name\": \"{{jsonPath request.body $.name}}\",\n  \"email\": \"{{faker email}}\",\n  \"createdAt\": \"{{now}}\",\n  \"requestedBy\": \"{{request.headers.x-user-id}}\"\n}"
      }
    }
  }'
```

When a POST request is sent with `{"name": "Alice"}`, the response might be:

```json
{
  "id": "550e8400-e29b-41d4-a716-446655440000",
  "name": "Alice",
  "email": "bob.smith@example.com",
  "createdAt": "2025-01-15T10:30:00+00:00",
  "requestedBy": "user-42"
}
```

## HTML Escaping

MockPilot disables HTML escaping in Handlebars by default, because it generates API responses rather than HTML pages. Characters like `<`, `>`, `&`, and `"` are output as-is without being escaped to HTML entities.
