# MockPilot Testcontainers - Go

A [Testcontainers](https://golang.testcontainers.org/) module for running [MockPilot](https://github.com/mockpilot/mockpilot) in integration tests.

## Installation

```bash
go get github.com/mockpilot/mockpilot-testcontainers-go
```

## Quick Start

```go
package myapi_test

import (
    "context"
    "io"
    "net/http"
    "testing"

    mockpilot "github.com/mockpilot/mockpilot-testcontainers-go"
)

func TestMyAPI(t *testing.T) {
    ctx := context.Background()

    container, err := mockpilot.Start(ctx)
    if err != nil {
        t.Fatal(err)
    }
    defer container.Terminate(ctx)

    // Register a stub
    _, err = container.StubFor(ctx, mockpilot.StubMapping{
        Request: mockpilot.RequestPattern{
            Method:  "GET",
            URLPath: "/api/users/1",
        },
        Response: mockpilot.ResponseDefinition{
            Status:  200,
            Body:    `{"id": 1, "name": "Alice"}`,
            Headers: map[string]string{"Content-Type": "application/json"},
        },
    })
    if err != nil {
        t.Fatal(err)
    }

    // Call the mock
    resp, err := http.Get(container.GetMockURL() + "/api/users/1")
    if err != nil {
        t.Fatal(err)
    }
    defer resp.Body.Close()

    body, _ := io.ReadAll(resp.Body)
    t.Logf("Response: %s", body)

    if resp.StatusCode != 200 {
        t.Fatalf("expected 200, got %d", resp.StatusCode)
    }
}
```

## Features

### Container Configuration

```go
// Default (mockpilot/mockpilot:latest)
container, err := mockpilot.Start(ctx)

// Specific tag
container, err := mockpilot.Start(ctx, mockpilot.WithTag("0.1.0"))

// Custom image
container, err := mockpilot.Start(ctx, mockpilot.WithImage("my-registry/mockpilot"))

// Custom startup timeout
container, err := mockpilot.Start(ctx, mockpilot.WithStartupTimeout(60 * time.Second))
```

### Stub Registration

```go
client := container.Client()

// Simple GET stub
client.StubFor(ctx, mockpilot.StubMapping{
    Request: mockpilot.RequestPattern{
        Method:  "GET",
        URLPath: "/api/health",
    },
    Response: mockpilot.ResponseDefinition{
        Status: 200,
        Body:   `{"status": "ok"}`,
    },
})

// POST with request matching
client.StubFor(ctx, mockpilot.StubMapping{
    Request: mockpilot.RequestPattern{
        Method:  "POST",
        URLPath: "/api/users",
        Headers: map[string]mockpilot.StringMatcher{
            "Content-Type": {EqualTo: "application/json"},
        },
        BodyPatterns: []mockpilot.StringMatcher{
            {EqualToJSON: `{"name": "Bob"}`},
        },
    },
    Response: mockpilot.ResponseDefinition{
        Status:  201,
        Body:    `{"id": 2, "name": "Bob"}`,
        Headers: map[string]string{"Content-Type": "application/json"},
    },
})

// URL path pattern matching
client.StubFor(ctx, mockpilot.StubMapping{
    Request: mockpilot.RequestPattern{
        Method:         "GET",
        URLPathPattern: `/api/users/[0-9]+`,
    },
    Response: mockpilot.ResponseDefinition{
        Status: 200,
        Body:   `{"id": 1, "name": "User"}`,
    },
})

// Query parameter matching
client.StubFor(ctx, mockpilot.StubMapping{
    Request: mockpilot.RequestPattern{
        Method:  "GET",
        URLPath: "/api/search",
        QueryParameters: map[string]mockpilot.StringMatcher{
            "q": {EqualTo: "test"},
        },
    },
    Response: mockpilot.ResponseDefinition{
        Status: 200,
        Body:   `{"results": []}`,
    },
})

// Response delay
client.StubFor(ctx, mockpilot.StubMapping{
    Request: mockpilot.RequestPattern{
        Method:  "GET",
        URLPath: "/api/slow",
    },
    Response: mockpilot.ResponseDefinition{
        Status:                 200,
        Body:                   `{"data": "delayed"}`,
        FixedDelayMilliseconds: 2000,
    },
})
```

### Stateful Stubs (Scenarios)

```go
client.StubFor(ctx, mockpilot.StubMapping{
    Request: mockpilot.RequestPattern{
        Method:  "GET",
        URLPath: "/api/counter",
    },
    ScenarioName:          "counter",
    RequiredScenarioState: "Started",
    NewScenarioState:      "incremented",
    Response: mockpilot.ResponseDefinition{
        Status: 200,
        Body:   `{"count": 1}`,
    },
})

client.StubFor(ctx, mockpilot.StubMapping{
    Request: mockpilot.RequestPattern{
        Method:  "GET",
        URLPath: "/api/counter",
    },
    ScenarioName:          "counter",
    RequiredScenarioState: "incremented",
    Response: mockpilot.ResponseDefinition{
        Status: 200,
        Body:   `{"count": 2}`,
    },
})
```

### Batch Operations

```go
// Create multiple stubs
client.BatchCreateStubs(ctx, []mockpilot.StubMapping{stub1, stub2, stub3})

// Delete multiple stubs
client.BatchDeleteStubs(ctx, []string{"id1", "id2"})
```

### OpenAPI Import

```go
spec := `{
    "openapi": "3.0.0",
    "info": {"title": "My API", "version": "1.0.0"},
    "paths": {
        "/api/users": {
            "get": {
                "responses": {
                    "200": {
                        "description": "User list"
                    }
                }
            }
        }
    }
}`

err := client.ImportOpenAPI(ctx, spec)
```

### Admin API Access

```go
client := container.Client()

// List stubs
stubs, err := client.ListStubs(ctx)

// Journal (request log)
journal, err := client.GetJournal(ctx)
count, err := client.GetJournalCount(ctx)

// Health & version
health, err := client.Health(ctx)
version, err := client.Version(ctx)

// Full reset
err = client.Reset(ctx)
```

### Test Helper Pattern

```go
func setupMockPilot(t *testing.T) *mockpilot.MockPilotContainer {
    t.Helper()
    ctx := context.Background()

    container, err := mockpilot.Start(ctx)
    if err != nil {
        t.Fatal(err)
    }

    t.Cleanup(func() {
        if err := container.Terminate(ctx); err != nil {
            t.Logf("failed to terminate MockPilot container: %v", err)
        }
    })

    return container
}

func TestExample(t *testing.T) {
    mp := setupMockPilot(t)

    _, err := mp.StubFor(context.Background(), mockpilot.StubMapping{
        Request: mockpilot.RequestPattern{Method: "GET", URLPath: "/hello"},
        Response: mockpilot.ResponseDefinition{Status: 200, Body: "world"},
    })
    if err != nil {
        t.Fatal(err)
    }

    // ... test code using mp.GetMockURL() ...
}
```

## Ports

| Port | Purpose |
|------|---------|
| 8080 | Mock server (receives traffic from your application under test) |
| 8081 | Admin API (stub management, journal, scenarios) |

Use `container.GetMockURL()` and `container.GetAdminURL()` to get the mapped URLs.

## Requirements

- Go 1.22+
- Docker
- testcontainers-go 0.34+

## Wire compatibility and validation

See [the shared conformance instructions](../CONFORMANCE.md) for native payload compatibility, unit/wire tests, and tests against a disposable server using `MOCKPILOT_ADMIN_URL` and `MOCKPILOT_MOCK_URL`.
