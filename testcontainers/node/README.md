# MockPilot Testcontainers - Node.js

A [Testcontainers](https://node.testcontainers.org/) module for running [MockPilot](https://github.com/mockpilot/mockpilot) in integration tests.

## Installation

```bash
npm install --save-dev mockpilot-testcontainers
```

## Quick Start

```typescript
import { MockPilotContainer } from "mockpilot-testcontainers";

describe("My API tests", () => {
  let mockpilot: MockPilotContainer;

  beforeAll(async () => {
    mockpilot = await MockPilotContainer.start();
  });

  afterAll(async () => {
    await mockpilot.stop();
  });

  afterEach(async () => {
    await mockpilot.reset();
  });

  it("should mock a GET endpoint", async () => {
    await mockpilot.stubFor({
      request: {
        method: "GET",
        urlPath: "/api/users/1",
      },
      response: {
        status: 200,
        body: JSON.stringify({ id: 1, name: "Alice" }),
        headers: { "Content-Type": "application/json" },
      },
    });

    const res = await fetch(`${mockpilot.getMockUrl()}/api/users/1`);
    const data = await res.json();
    expect(data.name).toBe("Alice");
  });
});
```

## Features

### Container Configuration

```typescript
// Default (mockpilot/mockpilot:latest)
const container = await MockPilotContainer.start();

// Specific tag
const container = await MockPilotContainer.start({ tag: "0.1.0" });

// Custom startup timeout
const container = await MockPilotContainer.start({
  startupTimeoutMs: 60_000,
});
```

### Stub Registration

```typescript
const client = container.client();

// Simple GET stub
await client.stubFor({
  request: { method: "GET", urlPath: "/api/health" },
  response: { status: 200, body: '{"status": "ok"}' },
});

// POST with request matching
await client.stubFor({
  request: {
    method: "POST",
    urlPath: "/api/users",
    headers: {
      "Content-Type": { equalTo: "application/json" },
    },
    bodyPatterns: [{ equalToJson: '{"name": "Bob"}' }],
  },
  response: {
    status: 201,
    body: '{"id": 2, "name": "Bob"}',
    headers: { "Content-Type": "application/json" },
  },
});

// URL pattern matching
await client.stubFor({
  request: {
    method: "GET",
    urlPathPattern: "/api/users/[0-9]+",
  },
  response: {
    status: 200,
    body: '{"id": 1, "name": "User"}',
  },
});

// Query parameter matching
await client.stubFor({
  request: {
    method: "GET",
    urlPath: "/api/search",
    queryParameters: {
      q: { equalTo: "test" },
    },
  },
  response: {
    status: 200,
    body: '{"results": []}',
  },
});

// Response delay
await client.stubFor({
  request: { method: "GET", urlPath: "/api/slow" },
  response: {
    status: 200,
    body: '{"data": "delayed"}',
    fixedDelayMilliseconds: 2000,
  },
});
```

### Stateful Stubs (Scenarios)

```typescript
await client.stubFor({
  request: { method: "GET", urlPath: "/api/counter" },
  scenarioName: "counter",
  requiredScenarioState: "Started",
  newScenarioState: "incremented",
  response: { status: 200, body: '{"count": 1}' },
});

await client.stubFor({
  request: { method: "GET", urlPath: "/api/counter" },
  scenarioName: "counter",
  requiredScenarioState: "incremented",
  response: { status: 200, body: '{"count": 2}' },
});
```

### Batch Operations

```typescript
// Create multiple stubs
await client.batchCreateStubs([stub1, stub2, stub3]);

// Delete multiple stubs
await client.batchDeleteStubs(["id1", "id2"]);
```

### OpenAPI Import

```typescript
const spec = JSON.stringify({
  openapi: "3.0.0",
  info: { title: "My API", version: "1.0.0" },
  paths: {
    "/api/users": {
      get: {
        responses: {
          "200": {
            description: "User list",
            content: {
              "application/json": {
                schema: { type: "array", items: { type: "object" } },
              },
            },
          },
        },
      },
    },
  },
});

await client.importOpenApi(spec);
```

### Admin API Access

```typescript
const client = container.client();

// List stubs
const stubs = await client.listStubs();

// Journal (request log)
const journal = await client.getJournal();
const count = await client.getJournalCount();

// Health & version
const health = await client.health();
const version = await client.version();

// Full reset
await client.reset();
```

## Ports

| Port | Purpose |
|------|---------|
| 8080 | Mock server (receives traffic from your application under test) |
| 8081 | Admin API (stub management, journal, scenarios) |

Use `container.getMockUrl()` and `container.getAdminUrl()` to get the mapped URLs.

## Requirements

- Node.js 18+
- Docker
- testcontainers 10.16+

## Wire compatibility and validation

See [the shared conformance instructions](../CONFORMANCE.md) for native payload compatibility, unit/wire tests, and tests against a disposable server using `MOCKPILOT_ADMIN_URL` and `MOCKPILOT_MOCK_URL`.
