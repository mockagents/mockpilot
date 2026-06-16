# Stub Matching

MockPilot uses a powerful matching engine to determine which stub should handle an incoming request. The engine combines trie-based O(log n) routing with weighted scoring and early termination for optimal performance.

## How Matching Works

When a request arrives:

1. **Trie lookup** -- The URL path is looked up in a trie data structure for O(depth) matching. Stubs with exact URL paths are indexed in the trie. Stubs using regex or template URL patterns fall back to a linear scan of a smaller set.

2. **Candidate scoring** -- Each candidate stub is scored using weighted matching across all request fields (method, URL, headers, query params, cookies, body).

3. **Priority resolution** -- If multiple stubs match, the one with the lowest priority number wins (priority 1 beats priority 5). If priorities are equal, the most recently created stub wins.

4. **Early termination** -- If a high-weight field (method or URL, weight 10.0) fails to match, the engine skips remaining fields immediately.

## Match Weights

Each request field has a weight that determines its importance in scoring:

| Field | Weight | Description |
|-------|--------|-------------|
| Method | 10.0 | HTTP method (GET, POST, etc.) |
| URL | 10.0 | URL path or pattern |
| Body | 5.0 | Request body patterns |
| Query params | 2.0 | URL query parameters |
| Headers | 1.0 | HTTP headers |
| Cookies | 1.0 | Cookie values |

High-weight mismatches (method, URL) cause early termination, avoiding unnecessary body or header checks.

## URL Patterns

MockPilot supports 6 types of URL matching:

### Exact URL (including query string)

```json
{
  "request": {
    "url": {"type": "Url", "value": "/api/users?page=1&limit=10"}
  }
}
```

### URL Path (ignoring query string)

```json
{
  "request": {
    "url": {"type": "UrlPath", "value": "/api/users"}
  }
}
```

This matches `/api/users`, `/api/users?page=1`, `/api/users?foo=bar`, etc.

### URL Regex

```json
{
  "request": {
    "url": {"type": "UrlRegex", "value": "/api/v\\d+/users.*"}
  }
}
```

### URL Path Regex (ignoring query string)

```json
{
  "request": {
    "url": {"type": "UrlPathRegex", "value": "/api/users/\\d+"}
  }
}
```

### URL Path Template

```json
{
  "request": {
    "url": {"type": "UrlPathTemplate", "value": "/api/users/{id}/posts/{postId}"}
  }
}
```

Template parameters (wrapped in `{}`) match any single path segment. For example, `/api/users/{id}` matches `/api/users/123` and `/api/users/abc`, but not `/api/users/123/posts`.

### Any URL

```json
{
  "request": {
    "url": {"type": "Any"}
  }
}
```

## StringPattern Types

MockPilot provides 15 pattern types in a single unified `StringPattern` enum (replacing WireMock's 30+ separate pattern classes). These patterns can be used for headers, query params, cookies, and body matching.

### Basic Patterns

#### EqualTo

Exact string match:

```json
{"type": "EqualTo", "value": "application/json"}
```

#### EqualToIgnoreCase

Case-insensitive string match:

```json
{"type": "EqualToIgnoreCase", "value": "application/json"}
```

#### Contains

Substring match:

```json
{"type": "Contains", "value": "json"}
```

#### NotContains

Inverse substring match:

```json
{"type": "NotContains", "value": "xml"}
```

#### Matches (Regex)

Regular expression match:

```json
{"type": "Matches", "value": "^/api/v\\d+/.*$"}
```

#### NotMatches

Inverse regex match:

```json
{"type": "NotMatches", "value": ".*error.*"}
```

#### Present

Value must exist (not null/absent):

```json
{"type": "Present"}
```

#### Absent

Value must not exist:

```json
{"type": "Absent"}
```

### JSON Patterns

#### EqualToJson

Deep JSON comparison with optional flexibility:

```json
{
  "type": "EqualToJson",
  "value": {
    "json": {"name": "John", "age": 30},
    "ignore_extra_elements": true,
    "ignore_array_order": false
  }
}
```

- `ignore_extra_elements`: When true, the actual JSON can have additional fields not in the expected JSON
- `ignore_array_order`: When true, arrays are compared as sets (order does not matter)

#### MatchesJsonPath

Match using JSONPath expressions:

```json
{"type": "MatchesJsonPath", "value": "$.store.book[0].title"}
```

This checks that the JSONPath expression matches at least one element in the JSON body.

#### MatchesJsonSchema

Validate against a JSON Schema:

```json
{
  "type": "MatchesJsonSchema",
  "value": {
    "type": "object",
    "required": ["name", "email"],
    "properties": {
      "name": {"type": "string"},
      "email": {"type": "string", "format": "email"}
    }
  }
}
```

### XML Patterns

#### EqualToXml

Exact XML comparison:

```json
{"type": "EqualToXml", "value": "<user><name>John</name></user>"}
```

#### MatchesXPath

Match using XPath expressions:

```json
{
  "type": "MatchesXPath",
  "value": {
    "expression": "//user/name",
    "namespaces": {}
  }
}
```

### Date/Time Patterns

#### Before / After / EqualToDateTime

Match values based on date/time comparison:

```json
{"type": "Before", "value": "2025-12-31T23:59:59Z"}
```

```json
{"type": "After", "value": "2025-01-01T00:00:00Z"}
```

```json
{"type": "EqualToDateTime", "value": "2025-06-15T12:00:00Z"}
```

## Logical Combinators

MockPilot supports logical combinators to compose complex patterns. This is a key advantage over WireMock, which requires multiple separate matchers.

### AND

All sub-patterns must match:

```json
{
  "type": "And",
  "value": [
    {"type": "Contains", "value": "hello"},
    {"type": "Contains", "value": "world"}
  ]
}
```

### OR

At least one sub-pattern must match:

```json
{
  "type": "Or",
  "value": [
    {"type": "EqualTo", "value": "application/json"},
    {"type": "EqualTo", "value": "application/xml"}
  ]
}
```

### NOT

The sub-pattern must not match:

```json
{
  "type": "Not",
  "value": {"type": "Contains", "value": "error"}
}
```

### Nested Combinators

Combinators can be nested arbitrarily:

```json
{
  "type": "And",
  "value": [
    {"type": "Contains", "value": "user"},
    {
      "type": "Not",
      "value": {"type": "Contains", "value": "admin"}
    },
    {
      "type": "Or",
      "value": [
        {"type": "Matches", "value": ".*@example\\.com$"},
        {"type": "Matches", "value": ".*@test\\.com$"}
      ]
    }
  ]
}
```

## Full Stub Example

Here is a complete stub that uses multiple matching features:

```bash
curl -X POST http://localhost:8081/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "name": "Create user with validation",
    "priority": 1,
    "request": {
      "method": "POST",
      "url": {"type": "UrlPath", "value": "/api/users"},
      "headers": {
        "content-type": {"type": "Contains", "value": "json"},
        "authorization": {"type": "Present"}
      },
      "queryParams": {
        "version": {"type": "Matches", "value": "v[0-9]+"}
      },
      "bodyPatterns": [
        {
          "type": "EqualToJson",
          "value": {
            "json": {"name": "John"},
            "ignore_extra_elements": true,
            "ignore_array_order": false
          }
        }
      ]
    },
    "response": {
      "status": 201,
      "headers": {
        "Content-Type": ["application/json"],
        "Location": ["/api/users/123"]
      },
      "body": {
        "type": "Json",
        "value": {"id": 123, "name": "John", "status": "created"}
      }
    }
  }'
```

## Priority System

Stubs have a `priority` field (default: 5). Lower numbers have higher priority:

- Priority 1: Highest priority (checked first)
- Priority 5: Default priority
- Priority 10: Lowest priority

When multiple stubs match a request with equal scores, priority determines which one wins. If priorities are also equal, the most recently created stub wins.

## Near-Miss Debugging

When a request does not match any stub, MockPilot calculates a Levenshtein distance score to show you the closest matching stubs. This helps you debug why a stub did not match.

Query near-misses via the admin API:

```bash
curl http://localhost:8081/near-misses
```

The response includes:

- The unmatched request details
- The closest matching stubs with per-field explanations
- Distance scores showing how close each field was to matching

For example, if you sent a request to `/api/user` but the stub expects `/api/users`, the near-miss report will show the URL distance and explain the mismatch.
