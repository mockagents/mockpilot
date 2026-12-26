# MockPilot Testcontainers - Java

A [Testcontainers](https://www.testcontainers.org/) module for running [MockPilot](https://github.com/mockpilot/mockpilot) in integration tests.

## Installation

### Maven

```xml
<dependency>
    <groupId>org.mockpilot</groupId>
    <artifactId>mockpilot-testcontainers</artifactId>
    <version>0.1.0</version>
    <scope>test</scope>
</dependency>
```

### Gradle

```groovy
testImplementation 'org.mockpilot:mockpilot-testcontainers:0.1.0'
```

## Quick Start

```java
import org.mockpilot.testcontainers.MockPilotContainer;
import org.mockpilot.testcontainers.MockPilotClient;
import org.mockpilot.testcontainers.StubMapping;
import org.junit.jupiter.api.Test;

class MyApiTest {

    @Test
    void testWithMockPilot() {
        try (MockPilotContainer mockpilot = new MockPilotContainer()) {
            mockpilot.start();

            // Register a stub
            mockpilot.stubFor(StubMapping.builder()
                .method("GET")
                .urlPath("/api/users/1")
                .status(200)
                .body("{\"id\": 1, \"name\": \"Alice\"}")
                .withResponseHeader("Content-Type", "application/json")
                .build());

            // Use getMockUrl() as your API base URL
            String baseUrl = mockpilot.getMockUrl();
            // e.g. configure your HTTP client with baseUrl + "/api/users/1"
        }
    }
}
```

## Features

### Container Configuration

```java
// Default image (mockpilot/mockpilot:latest)
MockPilotContainer container = new MockPilotContainer();

// Specific tag
MockPilotContainer container = new MockPilotContainer("0.1.0");
```

### Stub Registration

```java
MockPilotClient client = container.getClient();

// Simple GET stub
client.stubFor(StubMapping.builder()
    .method("GET")
    .urlPath("/api/health")
    .status(200)
    .body("{\"status\": \"ok\"}")
    .build());

// POST with request body matching
client.stubFor(StubMapping.builder()
    .method("POST")
    .urlPath("/api/users")
    .withRequestHeader("Content-Type", "application/json")
    .withRequestBodyEqualToJson("{\"name\": \"Bob\"}")
    .status(201)
    .body("{\"id\": 2, \"name\": \"Bob\"}")
    .withResponseHeader("Content-Type", "application/json")
    .build());

// URL path pattern matching
client.stubFor(StubMapping.builder()
    .method("GET")
    .urlPathPattern("/api/users/[0-9]+")
    .status(200)
    .body("{\"id\": 1, \"name\": \"User\"}")
    .build());

// Query parameter matching
client.stubFor(StubMapping.builder()
    .method("GET")
    .urlPath("/api/search")
    .withQueryParam("q", "test")
    .status(200)
    .body("{\"results\": []}")
    .build());

// Response delay simulation
client.stubFor(StubMapping.builder()
    .method("GET")
    .urlPath("/api/slow")
    .status(200)
    .body("{\"data\": \"delayed\"}")
    .withFixedDelay(2000)
    .build());
```

### Stateful Stubs (Scenarios)

```java
client.stubFor(StubMapping.builder()
    .method("GET")
    .urlPath("/api/counter")
    .inScenario("counter")
    .whenScenarioStateIs("Started")
    .willSetStateTo("incremented")
    .status(200)
    .body("{\"count\": 1}")
    .build());

client.stubFor(StubMapping.builder()
    .method("GET")
    .urlPath("/api/counter")
    .inScenario("counter")
    .whenScenarioStateIs("incremented")
    .status(200)
    .body("{\"count\": 2}")
    .build());
```

### OpenAPI Import

```java
String openApiSpec = "{ \"openapi\": \"3.0.0\", ... }";
client.importOpenApi(openApiSpec);
```

### Admin API Access

```java
MockPilotClient client = container.getClient();

// List all stubs
String stubs = client.listStubs();

// Get journal (request log)
String journal = client.getJournal();

// Check health
String health = client.health();

// Reset everything
client.reset();
```

## Ports

| Port | Purpose |
|------|---------|
| 8080 | Mock server (receives traffic from your application under test) |
| 8081 | Admin API (stub management, journal, scenarios) |

Use `container.getMockUrl()` and `container.getAdminUrl()` to get the mapped URLs.

## Requirements

- Java 11+
- Docker
- Testcontainers 1.20+

## Wire compatibility and validation

See [the shared conformance instructions](../CONFORMANCE.md) for native payload compatibility, unit/wire tests, and tests against a disposable server using `MOCKPILOT_ADMIN_URL` and `MOCKPILOT_MOCK_URL`.
