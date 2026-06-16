# WebSocket Protocol

MockPilot supports WebSocket mocking, allowing you to simulate real-time bidirectional communication. WebSocket stubs define URL patterns to match incoming connections and message exchanges for pattern-matched request/response pairs.

## Concepts

A WebSocket stub consists of:

- **URL pattern**: The WebSocket endpoint path to match (e.g., `/ws/chat`)
- **On connect message** (optional): A message sent immediately when a client connects
- **Message exchanges**: Ordered list of request pattern / response pairs

When a client sends a message that matches a request pattern, the corresponding response message is sent back, with an optional delay.

## Creating a WebSocket Stub

```bash
curl -X POST http://localhost:8081/websocket/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "name": "Chat WebSocket",
    "urlPattern": "/ws/chat",
    "onConnect": "Welcome to the chat!",
    "exchanges": [
      {
        "requestPattern": {"type": "EqualTo", "value": "ping"},
        "response": "pong",
        "delayMs": 100
      },
      {
        "requestPattern": {"type": "Contains", "value": "hello"},
        "response": "Hi there! How can I help you?",
        "delayMs": 500
      },
      {
        "requestPattern": {"type": "Matches", "value": "^/join (.+)$"},
        "response": "You joined the room",
        "delayMs": 200
      }
    ]
  }'
```

## WebSocket Stub Fields

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `name` | string | No | Human-readable name for the stub |
| `urlPattern` | string | Yes | URL path to match for WebSocket upgrade requests |
| `onConnect` | string | No | Message sent to client immediately after connection |
| `exchanges` | array | No | List of message exchange definitions |

### Message Exchange Fields

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `requestPattern` | StringPattern | Yes | Pattern to match against incoming messages |
| `response` | string | Yes | Message to send back when pattern matches |
| `delayMs` | number | No | Delay in milliseconds before sending the response |

## URL Matching

WebSocket stubs match on the URL path. Both exact matches and prefix matches are supported:

- `/ws/chat` matches requests to `/ws/chat` exactly
- `/ws/chat` also matches requests to `/ws/chat/room1` (prefix match)

## Using All Pattern Types

WebSocket message matching supports the full `StringPattern` enum, so you can use any of the 15 pattern types plus logical combinators:

```json
{
  "exchanges": [
    {
      "requestPattern": {
        "type": "And",
        "value": [
          {"type": "Contains", "value": "subscribe"},
          {"type": "MatchesJsonPath", "value": "$.channel"}
        ]
      },
      "response": "{"status": "subscribed"}"
    }
  ]
}
```

## Admin API

### List WebSocket Stubs

```bash
curl http://localhost:8081/websocket/stubs
```

### Create a WebSocket Stub

```bash
curl -X POST http://localhost:8081/websocket/stubs \
  -H "Content-Type: application/json" \
  -d '{ ... }'
```

### Delete a WebSocket Stub

```bash
curl -X DELETE http://localhost:8081/websocket/stubs/{id}
```

## Client Example

Connect to the WebSocket mock using any WebSocket client:

```javascript
const ws = new WebSocket("ws://localhost:8080/ws/chat");

ws.onopen = () => {
  console.log("Connected");
  // Will receive "Welcome to the chat!" from onConnect
};

ws.onmessage = (event) => {
  console.log("Received:", event.data);
};

// Send a message that matches a pattern
ws.send("ping");
// Will receive "pong" after 100ms

ws.send("hello, anyone there?");
// Will receive "Hi there! How can I help you?" after 500ms
```
