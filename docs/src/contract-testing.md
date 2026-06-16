# Contract Testing

MockPilot includes a built-in contract testing engine that detects drift between recorded API contracts and your current mock stubs. This helps ensure your mocks stay in sync with the real API.

## Concepts

A **contract** captures expected interactions between a consumer and a provider service. Each contract contains:

- **Name**: Descriptive name for the contract
- **Interactions**: List of request/response pairs that represent expected behavior
- **Source URL** (optional): Link to the contract source (e.g., a Pact broker)

A **drift report** compares a contract against current stubs and identifies differences.

## Drift Severity Levels

MockPilot classifies drift into four severity levels:

| Level | Description | Triggered By |
|-------|-------------|--------------|
| **NoDrift** | Contract and stubs are in sync | No differences found |
| **MinorDrift** | Small differences that may not break consumers | Field type changes, value changes, extra fields |
| **MajorDrift** | Significant changes that likely break consumers | Status code changes, missing response fields |
| **Broken** | Critical issues requiring immediate attention | Endpoint not mocked at all |

## Drift Types

The contract validator detects 8 types of drift:

| Drift Type | Severity | Description |
|------------|----------|-------------|
| `StatusCodeChanged` | Major | Response status code differs |
| `HeaderMissing` | Minor | Expected response header is absent |
| `HeaderValueChanged` | Minor | Response header value differs |
| `BodyFieldMissing` | Major | Expected JSON field is absent from response |
| `BodyFieldTypeChanged` | Minor | JSON field type changed (e.g., number to string) |
| `BodyFieldValueChanged` | Minor | JSON field value differs |
| `EndpointNotMocked` | Broken | No stub exists for a contract interaction |
| `ExtraFieldInMock` | Minor | Stub response has fields not in the contract |

## Creating a Contract

```bash
curl -X POST http://localhost:8081/contracts \
  -H "Content-Type: application/json" \
  -d '{
    "name": "user-service-contract",
    "interactions": [
      {
        "request": {
          "method": "GET",
          "url": "/api/users/1",
          "headers": {},
          "queryParams": {}
        },
        "response": {
          "status": 200,
          "headers": {"content-type": "application/json"},
          "body": "{\"id\": 1, \"name\": \"Alice\", \"email\": \"alice@example.com\"}"
        },
        "recordedAt": "2025-01-15T10:30:00Z"
      },
      {
        "request": {
          "method": "POST",
          "url": "/api/users",
          "headers": {},
          "queryParams": {}
        },
        "response": {
          "status": 201,
          "headers": {"content-type": "application/json"},
          "body": "{\"id\": 2, \"name\": \"Bob\"}"
        },
        "recordedAt": "2025-01-15T10:31:00Z"
      }
    ],
    "sourceUrl": "https://pact-broker.example.com/pacts/user-service"
  }'
```

## Validating a Contract

```bash
curl -X POST http://localhost:8081/contracts/{contract-id}/validate
```

Response (example with drift):

```json
{
  "contractId": "a1b2c3d4-...",
  "status": "majorDrift",
  "drifts": [
    {
      "driftType": "statusCodeChanged",
      "path": "$.status",
      "expected": "200",
      "actual": "500",
      "description": "Status code changed from 200 to 500 for GET /api/users/1"
    },
    {
      "driftType": "bodyFieldMissing",
      "path": "$.email",
      "expected": "\"alice@example.com\"",
      "actual": "",
      "description": "Field 'email' missing from stub response body"
    }
  ],
  "checkedAt": "2025-01-15T11:00:00Z"
}
```

Response (no drift):

```json
{
  "contractId": "a1b2c3d4-...",
  "status": "noDrift",
  "drifts": [],
  "checkedAt": "2025-01-15T11:00:00Z"
}
```

## Managing Contracts

### List All Contracts

```bash
curl http://localhost:8081/contracts
```

### Get a Specific Contract

```bash
curl http://localhost:8081/contracts/{contract-id}
```

### Delete a Contract

```bash
curl -X DELETE http://localhost:8081/contracts/{contract-id}
```

## Deep JSON Comparison

The contract validator performs deep recursive JSON comparison:

- **Object comparison**: All expected keys must be present with matching values in the stub response
- **Array comparison**: Element-by-element comparison at each index
- **Type checking**: Detects when a field changes type (e.g., number to string)
- **Extra field detection**: Identifies fields in the stub that are not in the contract
- **Path tracking**: Every drift includes the full JSON path (e.g., `$.users[0].email`)

## Workflow Example

A typical contract testing workflow:

1. **Record** interactions from the real API using MockPilot's recording feature
2. **Create a contract** from the recorded interactions
3. **Set up stubs** for your mock server
4. **Validate** the contract periodically to detect drift
5. **Fix** any broken or drifted stubs to keep mocks in sync

```bash
# Step 1: Record from real API
curl -X POST http://localhost:8081/recording/start \
  -d '{"targetUrl": "https://api.real-service.com"}'

# ... run your test suite against the mock port ...

curl -X POST http://localhost:8081/recording/stop

# Step 2: Create a contract from journal entries
# (export journal entries and create a contract)

# Step 3: Later, validate that stubs still match
curl -X POST http://localhost:8081/contracts/{id}/validate
```
