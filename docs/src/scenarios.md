# Scenarios

Scenarios enable stateful mock behavior. They let stubs respond differently based on the current state, which changes as requests are made. This is useful for simulating multi-step workflows like authentication flows, shopping cart operations, or pagination.

## Concepts

A **scenario** is a named state machine with:

- **Name**: Unique identifier for the scenario
- **Current state**: The active state (starts at "Started")
- **Namespace** (optional): Isolate scenarios into groups to prevent name collisions
- **Timeout** (optional): Automatically transition to a target state after a duration
- **States**: Defined states with optional descriptions and UI positioning data
- **Transitions**: Records of state changes triggered by stub matches

## How Scenarios Work

1. When a stub references a scenario with `requiredState`, it only matches if the scenario is currently in that state.
2. When a matching stub has a `newState`, the scenario transitions to that state after the response is sent.
3. All scenarios start in the "Started" state.

## Creating Stateful Stubs

### Step 1: First Request (Started State)

Create a stub that matches when the scenario is in the initial "Started" state:

```bash
curl -X POST http://localhost:8081/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "request": {
      "method": "GET",
      "url": {"type": "UrlPath", "value": "/api/cart"}
    },
    "response": {
      "status": 200,
      "body": {
        "type": "Json",
        "value": {"items": [], "total": 0}
      }
    },
    "scenario": {
      "name": "shopping-cart",
      "requiredState": "Started",
      "newState": "cart-viewed"
    }
  }'
```

### Step 2: Add Item (After Cart Viewed)

```bash
curl -X POST http://localhost:8081/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "request": {
      "method": "POST",
      "url": {"type": "UrlPath", "value": "/api/cart/items"}
    },
    "response": {
      "status": 201,
      "body": {
        "type": "Json",
        "value": {"items": [{"id": 1, "name": "Widget", "price": 9.99}], "total": 9.99}
      }
    },
    "scenario": {
      "name": "shopping-cart",
      "requiredState": "cart-viewed",
      "newState": "item-added"
    }
  }'
```

### Step 3: View Cart Again (After Item Added)

```bash
curl -X POST http://localhost:8081/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "request": {
      "method": "GET",
      "url": {"type": "UrlPath", "value": "/api/cart"}
    },
    "response": {
      "status": 200,
      "body": {
        "type": "Json",
        "value": {"items": [{"id": 1, "name": "Widget", "price": 9.99}], "total": 9.99}
      }
    },
    "scenario": {
      "name": "shopping-cart",
      "requiredState": "item-added"
    }
  }'
```

## Namespace Isolation

Namespaces prevent scenario name collisions when running multiple test suites or users:

```json
{
  "scenario": {
    "name": "checkout-flow",
    "namespace": "user-123"
  }
}
```

Scenarios in different namespaces are completely independent, even if they share the same name.

## Scenario Timeouts

You can configure a scenario to automatically revert to a target state after a timeout period. This is useful for simulating session expiry or temporary states.

The timeout is defined on the Scenario object:

```json
{
  "name": "auth-session",
  "timeout": {
    "durationSeconds": 300,
    "targetState": "Started"
  }
}
```

After 300 seconds of inactivity (no state transitions), the scenario automatically resets to the "Started" state.

## Admin API

### List All Scenarios

```bash
curl http://localhost:8081/scenarios
```

Response:

```json
[
  {
    "name": "shopping-cart",
    "currentState": "item-added",
    "createdAt": "2025-01-15T10:30:00Z",
    "lastTransitionAt": "2025-01-15T10:31:00Z"
  }
]
```

### Reset All Scenarios

```bash
curl -X POST http://localhost:8081/scenarios/reset
```

All scenarios revert to the "Started" state.

### Reset a Specific Scenario

```bash
curl -X POST http://localhost:8081/scenarios/shopping-cart/reset
```

## Improvements Over WireMock

MockPilot scenarios offer several advantages over WireMock:

| Feature | MockPilot | WireMock |
|---------|-----------|----------|
| Namespace isolation | Yes | No |
| Automatic timeouts | Yes | No |
| State visualization data | Yes | No |
| State descriptions | Yes | No |
| UI positioning | Yes | No |
