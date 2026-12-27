# Monitor and troubleshoot MockPilot

Open [the local admin UI](http://127.0.0.1:8081/__admin/ui/) or use your configured admin address with the same `/__admin/ui/` path. Select the server address in the top bar to connect with the admin key. The browser keeps the key in the current tab. Send mock traffic to the mock listener, which defaults to port 8080.

## Follow a request

1. Pick a time period on **Dashboard**. Select a metric or response class to open the corresponding list. Select **Live** to pause updates while investigating a burst of requests. The refresh button retrieves a new snapshot even when paused.
2. In **Request journal**, filter by method, status and outcome. Search for a path, a stub name or an event ID. Sorting by latency puts the slowest timed responses first.
3. Open a request to compare the recorded **Response** with its **Request**. The inspector retrieves the full journal entry by ID. Common credential fields in structured data are masked. Plain text and unrecognized fields can still contain sensitive data.
4. Check **Diagnostics** for the recorded match and field weights. For a miss, MockPilot also scores up to three nearby HTTP stubs using the **current** rules. A distance of zero means the request pattern matches. A scenario can still require a different state. Editing a stub changes future comparisons and leaves the recorded decision intact.
5. Open the matching stub to check its configured response, priority, delays, hit history and scenario. For a miss, **Create stub from request** starts with the method and path. Review the rule before saving. Sending the request again creates a new journal entry.

In **Stubs**, the protocol selector opens the HTTP, WebSocket, SSE, gRPC and GraphQL registries. HTTP rules support creation, editing, import and deletion. Other registries are read-only in this UI. The sidebar count shows registered HTTP stubs, including rules that have never been used.

## Inspect incoming callbacks

**Callbacks** shows incoming HTTP requests that have a path segment named `callback`, `callbacks`, `webhook` or `webhooks`, ignoring case. It also includes matches against a currently registered stub with `metadata.callback` set to `true`. A query parameter alone does not classify a callback. For a custom path, removing the tag or deleting the stub changes how older requests are classified.

For example, choose **Callback stub**, set the method to `POST`, set the path to `/events/payment`, and leave **Tag as an incoming callback** checked. Set the response status to `202` and save. Send a sample delivery to the default local mock listener.

```sh
curl -i -X POST http://127.0.0.1:8080/events/payment -H 'Content-Type: application/json' -d '{"event":"payment.received"}'
```

Open the new row to inspect the received payload and the acknowledgement MockPilot returned. This view does not send outbound webhooks or track delivery to another server.

## Understand the numbers

- The dashboard and reports use up to the latest 10,000 retained journal entries. A banner indicates an incomplete sample. Time filters apply to that sample. Entries outside server retention cannot be recovered here.
- The journal covers the HTTP handler and recorded WebSocket exchanges. Dedicated SSE, gRPC and GraphQL responses bypass the journal. A WebSocket exchange counts once and can have a duration of zero.
- The match rate divides matched entries by the number of entries in the selected period. **Errors** counts each unmatched request, status of 400 or higher, or reported response rendering failure once. A configured 500 counts as both a match and an error. A successful recording proxy response counts as proxied, outside the unmatched error category.
- Latency includes configured delays. Averages and the nearest-rank 95th percentile exclude missing durations and include zero. A missing recorded response appears without an inferred status.
- Visible tabs poll every five seconds. The admin event stream triggers additional refreshes on changes and reconnects. **Live** indicates automatic refresh. **Settings** shows the separate stream status and the last successful refresh.

## Generate a report

Select **Generate report**. Choose a time range, request type and optional HTTP stub. The preview groups records by method and path and lists the endpoints with the most errors first. Downloads include every group, across all pages. CSV contains endpoint metrics and scope information. JSON also includes the full summary and status counts.

By default, downloads use report-specific references such as `E001`. Enable **Include endpoint paths in downloads** only if sharing paths is appropriate. Both formats omit query strings, headers, payloads and raw match explanations. The browser generates the files locally.
