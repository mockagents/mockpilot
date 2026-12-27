---
title: MockPilot
description: Mock APIs, simulate failures, and test integrations with MockPilot.
hide:
  - toc
---

<div class="mp-home" markdown="1">
<section class="mp-hero" markdown="1">
<div class="mp-hero-copy" markdown="1">
<p class="mp-eyebrow"><span aria-hidden="true"></span>MEET YOUR NEXT TEST DEPENDENCY</p>
<h1>Mock APIs.<br><span>Build with confidence.</span></h1>
<p class="mp-lead">Give your application the responses it needs. MockPilot brings API mocks, stateful scenarios, and failure simulation together in a Rust server you can run locally.</p>
<div class="mp-actions" markdown="1">

[Get started &rarr;](quickstart.md){ .md-button .md-button--primary }
[View on GitHub](https://github.com/mockagents/mockpilot){ .md-button }

</div>
<p class="mp-hero-note">Open source. Apache-2.0. Built for your development workflow.</p>
</div>
<div class="mp-terminal" markdown="1">
<div class="mp-terminal-bar"><span class="mp-terminal-dots" aria-hidden="true"><i></i><i></i><i></i></span><span>your first mock</span><span class="mp-terminal-badge">LOCAL</span></div>
<div class="mp-terminal-body">
<p class="mp-terminal-caption">01 / START YOUR SERVER</p>
<pre><code><span class="mp-prompt">$</span> mockpilot start --bind 127.0.0.1
<span class="mp-output">Mock       127.0.0.1:8080
Admin API  127.0.0.1:8081</span></code></pre>
<p class="mp-terminal-caption">02 / CREATE A STUB IN THE QUICKSTART</p>
<div class="mp-route"><span class="mp-method">GET</span><span>/api/hello</span><span class="mp-status">200 OK</span></div>
<p class="mp-terminal-caption">03 / CALL YOUR ENDPOINT</p>
<pre><code><span class="mp-prompt">$</span> curl 127.0.0.1:8080/api/hello
{
  <span class="mp-json-key">"message"</span>: <span class="mp-json-value">"Hello from MockPilot"</span>
}</code></pre>
<p class="mp-terminal-footnote">Example response after creating the quickstart stub.</p>
</div>
<div class="mp-terminal-link" markdown="1">

[Build this mock, step by step &rarr;](quickstart.md)

</div>
</div>
</section>
<div class="mp-protocols" markdown="1">
<span class="mp-protocol-label">ONE TOOL. MORE CONNECTIONS.</span>

[HTTP](protocols/http.md) &middot; [WebSocket](protocols/websocket.md) &middot; [SSE](protocols/sse.md) &middot; [GraphQL](protocols/graphql.md) &middot; [gRPC (JSON)](protocols/grpc.md)

</div>
<section class="mp-section" markdown="1">
<p class="mp-eyebrow">FROM HAPPY PATHS TO EDGE CASES</p>

## Make your dependencies predictable.

<p class="mp-section-intro">Define the behavior you want to test, then exercise it on your terms.</p>
<div class="mp-features" markdown="1">
<div class="mp-feature" markdown="1">
<span class="mp-feature-icon" aria-hidden="true">:material-tune-variant:</span>

### Match the details

Choose responses by URL, method, headers, query parameters, or body patterns. Inspect near misses when a request does not match.

[Explore matching &rarr;](stub-matching.md)

</div>
<div class="mp-feature" markdown="1">
<span class="mp-feature-icon" aria-hidden="true">:material-source-branch:</span>

### Go beyond one response

Model a sequence of requests with stateful scenarios. Move between states to exercise the next step in your application.

[Build a scenario &rarr;](scenarios.md)

</div>
<div class="mp-feature" markdown="1">
<span class="mp-feature-icon" aria-hidden="true">:material-file-code-outline:</span>

### Start with your spec

Import an OpenAPI specification through the Admin API to generate endpoint stubs and sample response data.

[Import OpenAPI &rarr;](openapi-import.md)

</div>
<div class="mp-feature" markdown="1">
<span class="mp-feature-icon" aria-hidden="true">:material-replay:</span>

### Record, then replay

Capture responses from an upstream service and turn them into stubs you can reuse in development and tests.

[Record traffic &rarr;](recording-playback.md)

</div>
<div class="mp-feature" markdown="1">
<span class="mp-feature-icon" aria-hidden="true">:material-timer-outline:</span>

### Test the difficult paths

Return an error status or add a response delay. Check how your client handles slow services and failed requests.

[Configure responses &rarr;](protocols/http.md)

</div>
<div class="mp-feature" markdown="1">
<span class="mp-feature-icon" aria-hidden="true">:material-view-dashboard-outline:</span>

### See what happened

Manage stubs and inspect the request journal through the Admin API or the dashboard included in a UI-enabled build.

[Meet the Admin API &rarr;](api-reference.md)

</div>
</div>
</section>
<section class="mp-section mp-workflow-section" markdown="1">
<p class="mp-eyebrow">FIND YOUR STARTING POINT</p>

## Fits the way you build.

<div class="mp-workflows" markdown="1">
<div class="mp-workflow" markdown="1">
<span class="mp-step">01</span>

### Develop

Run a local server, create your first endpoint, and connect your application to it.

[Install MockPilot &rarr;](installation.md)

</div>
<div class="mp-workflow" markdown="1">
<span class="mp-step">02</span>

### Test

Bring mocks into your integration tests with the repository's Testcontainers integrations.

[Explore Testcontainers &rarr;](testcontainers.md)

</div>
<div class="mp-workflow" markdown="1">
<span class="mp-step">03</span>

### Migrate

Map your existing patterns and learn the differences when moving to MockPilot.

[From WireMock](migration/from-wiremock.md) &middot; [From MockServer](migration/from-mockserver.md)

</div>
</div>
</section>
<section class="mp-closing" markdown="1">
<div markdown="1">
<p class="mp-eyebrow">YOUR NEXT TEST STARTS HERE</p>

## A mock you control.<br>A workflow you can trust.

Create an endpoint and see your first response.

</div>
<div class="mp-closing-action" markdown="1">

[Build your first mock &rarr;](quickstart.md){ .md-button .md-button--primary }

</div>
</section>
<p class="mp-companion">Testing AI integrations? Meet <a href="https://mockagents.github.io/mockagents/">MockAgents &nearr;</a>, our companion project for mocking AI services.</p>
</div>
