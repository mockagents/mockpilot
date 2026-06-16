# Testcontainers

MockPilot provides Testcontainers modules for popular languages, making it easy to spin up a MockPilot instance in your integration tests.

> **Note**: Testcontainers modules are currently in development. This page describes the planned functionality.

## Overview

[Testcontainers](https://testcontainers.com/) is a library for running Docker containers in tests. MockPilot's Testcontainers modules start a MockPilot Docker container, wait for it to be ready, and provide a typed client for managing stubs.

## Java

```java
@Testcontainers
class UserServiceTest {

    @Container
    static MockPilotContainer mockPilot = new MockPilotContainer("mockpilot/mockpilot:latest")
        .withMockPort(8080)
        .withAdminPort(8081);

    @Test
    void testGetUser() {
        // Create a stub
        mockPilot.stubFor(
            get("/api/users/1")
                .willReturn(jsonResponse(200, Map.of(
                    "id", 1,
                    "name", "Alice"
                )))
        );

        // Call the mock
        var response = httpClient.send(
            HttpRequest.newBuilder()
                .uri(URI.create(mockPilot.getMockUrl() + "/api/users/1"))
                .build(),
            HttpResponse.BodyHandlers.ofString()
        );

        assertEquals(200, response.statusCode());

        // Verify the request was made
        var journal = mockPilot.getJournal();
        assertEquals(1, journal.size());
    }
}
```

### Maven Dependency

```xml
<dependency>
    <groupId>io.mockpilot</groupId>
    <artifactId>mockpilot-testcontainers</artifactId>
    <version>0.1.0</version>
    <scope>test</scope>
</dependency>
```

## Node.js / TypeScript

```typescript
import { MockPilotContainer } from "@mockpilot/testcontainers";

describe("User Service", () => {
  let mockPilot: MockPilotContainer;

  beforeAll(async () => {
    mockPilot = await new MockPilotContainer().start();
  });

  afterAll(async () => {
    await mockPilot.stop();
  });

  it("should return user", async () => {
    // Create a stub
    await mockPilot.createStub({
      request: {
        method: "GET",
        url: { type: "UrlPath", value: "/api/users/1" },
      },
      response: {
        status: 200,
        body: {
          type: "Json",
          value: { id: 1, name: "Alice" },
        },
      },
    });

    // Call the mock
    const response = await fetch(`${mockPilot.getMockUrl()}/api/users/1`);
    const data = await response.json();

    expect(data.name).toBe("Alice");
  });
});
```

### npm Package

```bash
npm install --save-dev @mockpilot/testcontainers
```

## Python

```python
import pytest
from mockpilot_testcontainers import MockPilotContainer

@pytest.fixture(scope="module")
def mockpilot():
    with MockPilotContainer() as container:
        yield container

def test_get_user(mockpilot):
    # Create a stub
    mockpilot.create_stub(
        request={"method": "GET", "url": {"type": "UrlPath", "value": "/api/users/1"}},
        response={
            "status": 200,
            "body": {"type": "Json", "value": {"id": 1, "name": "Alice"}},
        },
    )

    # Call the mock
    import requests
    resp = requests.get(f"{mockpilot.mock_url}/api/users/1")
    assert resp.status_code == 200
    assert resp.json()["name"] == "Alice"
```

### pip Package

```bash
pip install mockpilot-testcontainers
```

## Go

```go
package user_test

import (
    "context"
    "testing"

    "github.com/mockpilot/mockpilot-testcontainers-go"
)

func TestGetUser(t *testing.T) {
    ctx := context.Background()

    container, err := mockpilot.Start(ctx)
    if err != nil {
        t.Fatal(err)
    }
    defer container.Terminate(ctx)

    // Create a stub
    err = container.CreateStub(ctx, mockpilot.Stub{
        Request: mockpilot.Request{
            Method: "GET",
            URL:    mockpilot.URLPath("/api/users/1"),
        },
        Response: mockpilot.Response{
            Status:   200,
            JSONBody: map[string]any{"id": 1, "name": "Alice"},
        },
    })
    if err != nil {
        t.Fatal(err)
    }

    // Call the mock
    resp, err := http.Get(container.MockURL() + "/api/users/1")
    if err != nil {
        t.Fatal(err)
    }
    defer resp.Body.Close()

    if resp.StatusCode != 200 {
        t.Errorf("expected 200, got %d", resp.StatusCode)
    }
}
```

### Go Module

```bash
go get github.com/mockpilot/mockpilot-testcontainers-go
```

## Container Configuration

All Testcontainers modules support the same configuration options:

| Option | Default | Description |
|--------|---------|-------------|
| Mock port | 8080 | Port for the mock server |
| Admin port | 8081 | Port for the admin API |
| Image | `mockpilot/mockpilot:latest` | Docker image to use |
| Storage | `memory` | Storage backend (memory recommended for tests) |
| Startup timeout | 30s | Maximum time to wait for container readiness |
