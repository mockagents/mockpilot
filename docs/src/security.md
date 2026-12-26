# Security

MockPilot is a developer tool, but the **admin API is powerful**: it can create,
update, and delete stubs, start recording proxies, read the full request journal
(which may contain sensitive request/response data), import OpenAPI specs, and
reset all state. Treat the admin port as a privileged control plane.

This page describes MockPilot's security model and the knobs you should set
before exposing it beyond your own machine.

## Bind addresses

MockPilot runs two servers on two ports, with different defaults on purpose:

| Server | Default bind | Why |
|--------|--------------|-----|
| Mock (`8080`) | `0.0.0.0` (all interfaces) | Your app-under-test and other containers need to reach it |
| Admin (`8081`) | `127.0.0.1` (localhost only) | It's powerful and unauthenticated by default |

Override with `--bind` / `MOCKPILOT_BIND` and `--admin-bind` /
`MOCKPILOT_ADMIN_BIND`. Only expose the admin API beyond `127.0.0.1` when the
network is trusted/isolated or you've enabled an API key.

## Admin API key (optional auth)

Set an API key to require authentication on every admin request:

```bash
mockpilot start --admin-bind 0.0.0.0 --admin-api-key "$(openssl rand -hex 16)"
# or
MOCKPILOT_ADMIN_API_KEY=secret mockpilot start
```

When a key is configured, every admin request must present it via either header:

```bash
curl http://host:8081/stubs -H "X-API-Key: secret"
curl http://host:8081/stubs -H "Authorization: Bearer secret"
```

- `/health` and `/version` are exempt so health checks keep working.
- Requests with a missing or wrong key get `401 Unauthorized`.
- When no key is set, the API is open — rely on the `127.0.0.1` admin bind.

## Docker

Inside a container the admin API must bind to `0.0.0.0` for the mapped port to
be reachable from the host — the container boundary is the trust boundary. The
provided compose files set `MOCKPILOT_ADMIN_BIND=0.0.0.0`. **Only publish port
`8081` to networks you trust, and set `MOCKPILOT_ADMIN_API_KEY` if it may be
reachable by others.**

## Recording proxy (SSRF protection)

`POST /recording/start` forwards unmatched requests to the `targetUrl` you
provide, so the target is validated to prevent server-side request forgery:

- Only `http` and `https` schemes are accepted.
- Loopback, link-local, private, unspecified, and IPv4-mapped IPv6 internal
  addresses are rejected with `400` (e.g. `127.0.0.1`, `localhost`,
  `169.254.169.254`, `10.0.0.0/8`, `[::1]`, `[fe80::1]`, `[::ffff:127.0.0.1]`).
- The proxy client has connect/request timeouts (default 5s/30s) so a hanging
  target can't block requests.

Sensitive headers (`Authorization`, `X-API-Key`, `Cookie` by default, plus any
you pass in `sensitiveHeaders`) are stripped from recorded stubs so credentials
aren't persisted. See [Recording & Playback](recording-playback.md).

## Request limits

To protect against resource exhaustion, MockPilot enforces:

| Limit | Value | Response when exceeded |
|-------|-------|------------------------|
| Mock request body | 10 MiB | `413 Payload Too Large` |
| Admin request body | 16 MiB | `413 Payload Too Large` |
| Batch create/delete size | 1000 items | `422 Unprocessable Entity` |
| `GET /journal?limit=` | capped at 1000 | clamped silently |

## Fail-fast validation

Stubs that use features which aren't honored at serve time are rejected at
creation/update with `422` and a JSON error body naming the offending feature
(rather than silently never matching or returning an empty body):

- Unimplemented match patterns: `EqualToXml`, `MatchesXPath`, `Before`, `After`,
  `EqualToDateTime`, `MatchesJsonSchema`.
- Unimplemented response features: `ResponseBody::File`, the
  `LogNormal` / `ChunkedDribble` delay types, `fault` injection, and
  per-stub `proxy_base_url`.

Stubs stored before this validation existed are grandfathered on update: a
`PUT /stubs/{id}` may keep an unsupported feature the stored stub already has
(it stays ignored at serve time), but cannot introduce a new one.

## Destructive endpoints

`POST /reset` wipes all stubs, journal entries, and scenario state, so it
requires explicit confirmation — it returns `400` with an error body unless
called with `?confirm=true`. This guards against accidental or stray resets
(a mistyped script, a health-check probe). It is deliberately not applied to
the scoped deletion endpoints (`DELETE /journal`, `POST /stubs/batch/delete`),
which are routinely called in test loops and only delete what they name.

Note the confirmation parameter is **not** CSRF protection — a forged
cross-site request can include `?confirm=true` just as easily. If the admin
port is reachable from a browser you don't fully control, configure an
[admin API key](#admin-api-key-optional-auth): cross-site forms cannot set the
`X-API-Key` / `Authorization` headers, so the key also blocks CSRF.

## CORS

The admin API uses a **permissive** CORS policy by default so the embedded web
UI and local tools can call it from a browser. To restrict cross-origin access,
set `admin_allowed_origins` (config) or `MOCKPILOT_ADMIN_ALLOWED_ORIGINS`
(comma-separated env) to an explicit origin list. If you expose the admin API,
prefer enabling an API key and/or restricting origins rather than relying on the
default permissive policy.

## Checklist for exposing the admin API

1. Set `--admin-api-key` (or `MOCKPILOT_ADMIN_API_KEY`).
2. Bind only as widely as needed (`--admin-bind`).
3. Publish the admin port only to trusted networks.
4. Remember the journal can contain sensitive captured traffic.
