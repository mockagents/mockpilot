# Server-Sent Events (SSE)

MockPilot supports Server-Sent Events (SSE) for simulating real-time server push. SSE stubs define a URL pattern and a sequence of events to stream to connected clients.

## Concepts

An SSE stub consists of:

- **URL pattern**: The endpoint path to match (e.g., `/events`)
- **Events**: An ordered list of SSE events to send
- **Repeat**: Whether to loop the event sequence after completing it

Each event can have:

- **Event type**: The SSE `event:` field (optional, defaults to `message` in most clients)
- **Data**: The SSE `data:` field (the payload)
- **ID**: The SSE `id:` field (optional)
- **Delay**: Milliseconds to wait before sending this event (default: 1000ms)

## Creating an SSE Stub

```bash
curl -X POST http://localhost:8081/sse/stubs \
  -H "Content-Type: application/json" \
  -d '{
    "id": "00000000-0000-0000-0000-000000000000",
    "name": "Stock price stream",
    "urlPattern": "/api/stocks/stream",
    "events": [
      {
        "eventType": "price-update",
        "data": "{\"symbol\": \"AAPL\", \"price\": 150.25}",
        "id": "1",
        "delayMs": 1000
      },
      {
        "eventType": "price-update",
        "data": "{\"symbol\": \"AAPL\", \"price\": 151.00}",
        "id": "2",
        "delayMs": 2000
      },
      {
        "eventType": "price-update",
        "data": "{\"symbol\": \"AAPL\", \"price\": 149.75}",
        "id": "3",
        "delayMs": 1500
      }
    ],
    "repeat": true
  }'
```

## SSE Stub Fields

| Field | Type | Required | Default | Description |
|-------|------|----------|---------|-------------|
| `id` | UUID string | Yes | -- | Use the nil UUID above to request a generated ID |
| `name` | string | No | null | Human-readable name |
| `urlPattern` | string | Yes | -- | URL path to match |
| `events` | array | Yes | -- | Ordered list of events to stream |
| `repeat` | boolean | No | false | Loop the event sequence |

### SSE Event Fields

| Field | Type | Required | Default | Description |
|-------|------|----------|---------|-------------|
| `eventType` | string | No | null | SSE event type (the `event:` line) |
| `data` | string | Yes | -- | Event payload (the `data:` line) |
| `id` | string | No | null | Event ID (the `id:` line) |
| `delayMs` | number | No | 1000 | Delay in milliseconds before sending |

## Repeat Mode

When `repeat` is `true`, the event sequence loops indefinitely. After the last event is sent, the sequence starts again from the first event. This is useful for simulating continuous data streams.

When `repeat` is `false` (the default), the event sequence is sent once and the response body ends. An empty finite sequence ends immediately. Browser `EventSource` clients may reconnect after the stream ends; call `source.close()` if your test should consume it only once.

A repeating stub must contain at least one event. `POST /sse/stubs` returns `422` with a JSON error for `repeat: true` and an empty `events` list. Legacy empty repeating definitions already in storage end safely when requested.

An event may use `delayMs: 0`. Zero-delay streams yield between events so other requests and cancellation can run; this does not impose a rate limit. Use a positive delay to model paced streams. Dropping or cancelling the stream releases pending delays.

## Admin API

### List SSE Stubs

```bash
curl http://localhost:8081/sse/stubs
```

### Create an SSE Stub

```bash
curl -X POST http://localhost:8081/sse/stubs \
  -H "Content-Type: application/json" \
  -d '{ ... }'
```

### Get an SSE Stub

```bash
curl http://localhost:8081/sse/stubs/{id}
```

### Delete an SSE Stub

```bash
curl -X DELETE http://localhost:8081/sse/stubs/{id}
```

## Client Example

Connect to the SSE endpoint using the EventSource API:

```javascript
const source = new EventSource("http://localhost:8080/api/stocks/stream");

source.addEventListener("price-update", (event) => {
  const data = JSON.parse(event.data);
  console.log(`${data.symbol}: $${data.price}`);
  console.log("Event ID:", event.lastEventId);
});

source.onerror = (event) => {
  console.log("SSE connection error");
};
```

The server requires `Accept: text/event-stream`. Browser `EventSource` sets this header automatically. For curl, include it explicitly:

```bash
curl -N -H 'Accept: text/event-stream' http://localhost:8080/api/stocks/stream
```

Output:

```
event: price-update
id: 1
data: {"symbol": "AAPL", "price": 150.25}

event: price-update
id: 2
data: {"symbol": "AAPL", "price": 151.00}

event: price-update
id: 3
data: {"symbol": "AAPL", "price": 149.75}
```

## Use Cases

- **Real-time dashboards**: Simulate streaming data for dashboard testing
- **Notification systems**: Mock push notification streams
- **Live feeds**: Simulate news feeds, chat messages, or activity streams
- **Progress tracking**: Mock long-running job progress updates
