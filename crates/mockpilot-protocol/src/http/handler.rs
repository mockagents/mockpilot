use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use mockpilot_core::journal::{RecordedRequest, RecordedResponse, ServeEvent};
use mockpilot_core::matching::{HttpMethod, MatchResult, StubRouter};
use mockpilot_core::recording::{RecordedInteraction, RecordingProcessor, RecordingState};
use mockpilot_core::stub::{ResponseBody, StubMapping};
use mockpilot_core::template::TemplateEngine;
use mockpilot_storage::traits::Storage;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;

/// Shared application state for the HTTP handler.
pub struct AppState {
    pub storage: Arc<Storage>,
    pub router: Arc<RwLock<StubRouter>>,
    pub template_engine: Arc<TemplateEngine>,
    pub recording_state: Arc<RwLock<RecordingState>>,
    pub recording_processor: Arc<RwLock<RecordingProcessor>>,
    pub http_client: reqwest::Client,
    /// Maximum journal entries to retain; older ones are evicted after each
    /// write. 0 disables eviction (unbounded).
    pub journal_max_entries: u64,
}

pub struct HttpHandler;

impl HttpHandler {
    /// Handle an incoming HTTP request: match against stubs, return response.
    pub async fn handle_request(
        State(state): State<Arc<AppState>>,
        method: Method,
        uri: Uri,
        headers: HeaderMap,
        body: axum::body::Bytes,
    ) -> axum::response::Response {
        // Admission precedes matching and is held through journal, scenario,
        // hit-counter and recording writes. Keep admitted work alive on client
        // cancellation so detached SQLite blocking operations cannot outlive
        // the reset gate.
        let guard = state.storage.isolation.gate.clone().read_owned().await;
        tokio::spawn(async move {
            let _guard = guard;
            Self::handle_admitted(state, method, uri, headers, body).await
        })
        .await
        .unwrap_or_else(|error| {
            tracing::error!("Mock request task failed: {error}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        })
    }

    async fn handle_admitted(
        state: Arc<AppState>,
        method: Method,
        uri: Uri,
        headers: HeaderMap,
        body: axum::body::Bytes,
    ) -> axum::response::Response {
        let start = Instant::now();

        // Check for SSE requests first
        if let Some(sse_response) =
            crate::sse::SseHandler::try_handle(&state.storage, &uri, &headers).await
        {
            return sse_response;
        }

        // Check for gRPC requests (content-type contains "grpc")
        {
            let req_headers = extract_headers(&headers);
            if method == Method::POST && crate::grpc::GrpcHandler::is_grpc_request(&req_headers) {
                let body_str = if body.is_empty() {
                    None
                } else {
                    String::from_utf8(body.to_vec()).ok()
                };
                if let Some(grpc_response) = crate::grpc::GrpcHandler::handle(
                    &state.storage,
                    uri.path(),
                    body_str.as_deref(),
                )
                .await
                {
                    // Apply delay if configured
                    if let Some(delay_ms) = grpc_response.delay_ms {
                        if delay_ms > 0 {
                            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                        }
                    }

                    let response_body =
                        serde_json::to_string(&grpc_response.body).unwrap_or_default();
                    return axum::http::Response::builder()
                        .status(StatusCode::OK)
                        .header("Content-Type", "application/grpc+json")
                        .header("grpc-status", grpc_response.grpc_status.to_string())
                        .body(Body::from(response_body))
                        .unwrap_or_else(|_| {
                            axum::http::Response::builder()
                                .status(StatusCode::INTERNAL_SERVER_ERROR)
                                .body(Body::from("gRPC handler error"))
                                .unwrap()
                        });
                }
                // If no gRPC stub matched, return gRPC-formatted not-found
                return axum::http::Response::builder()
                    .status(StatusCode::OK)
                    .header("Content-Type", "application/grpc+json")
                    .header("grpc-status", "5") // NOT_FOUND
                    .body(Body::from(r#"{"error":"No matching gRPC stub found"}"#))
                    .unwrap_or_else(|_| {
                        axum::http::Response::builder()
                            .status(StatusCode::INTERNAL_SERVER_ERROR)
                            .body(Body::from("gRPC handler error"))
                            .unwrap()
                    });
            }
        }

        // Check for GraphQL requests: route any POST whose body is a GraphQL
        // request to a matching GraphqlStub, regardless of path. Falls through
        // to normal HTTP stub matching when no GraphQL stub matches (so a plain
        // `POST /graphql` HTTP stub still works, and GraphQL can live at any
        // path, e.g. /api/graphql).
        if method == Method::POST && !body.is_empty() {
            let body_str = String::from_utf8(body.to_vec()).unwrap_or_default();
            if let Some(gql_response) =
                crate::graphql::try_handle_graphql_request(&state.storage, &body_str).await
            {
                let status = StatusCode::from_u16(gql_response.status).unwrap_or(StatusCode::OK);
                return axum::http::Response::builder()
                    .status(status)
                    .header("Content-Type", gql_response.content_type)
                    .body(Body::from(gql_response.body))
                    .unwrap_or_else(|_| {
                        axum::http::Response::builder()
                            .status(StatusCode::INTERNAL_SERVER_ERROR)
                            .body(Body::from("GraphQL handler error"))
                            .unwrap()
                    });
            }
        }

        // Build IncomingRequest
        let incoming = mockpilot_core::matching::request_matcher::IncomingRequest {
            method: method.as_str().parse().unwrap_or(HttpMethod::Any),
            url: uri.to_string(),
            headers: extract_headers(&headers),
            query_params: extract_query_params(&uri),
            cookies: extract_cookies(&headers),
            body: if body.is_empty() {
                None
            } else {
                String::from_utf8(body.to_vec()).ok()
            },
        };

        // Find candidate stubs from trie
        let router = state.router.read().await;
        let candidates = router.find_candidates(&incoming);
        drop(router);

        // Batch-fetch all candidates in one storage call instead of one query
        // per candidate (MP-006). `candidates` is already priority-ordered.
        let fetched = state
            .storage
            .stubs
            .get_by_ids(&candidates)
            .await
            .unwrap_or_default();
        let by_id: HashMap<uuid::Uuid, StubMapping> =
            fetched.into_iter().map(|s| (s.id, s)).collect();

        // Full match against candidates
        let mut best_match: Option<(StubMapping, MatchResult)> = None;

        for stub_id in candidates {
            if let Some(stub) = by_id.get(&stub_id) {
                let result = stub.request.match_request(&incoming);
                if result.is_exact {
                    // Check scenario state if stub has scenario requirements
                    if let Some(ref scenario_ref) = stub.scenario {
                        if let Some(ref required_state) = scenario_ref.required_state {
                            // Get or create scenario
                            let scenario = state.storage.scenarios.get(&scenario_ref.name).await;
                            let current_state = match scenario {
                                Ok(Some(s)) => {
                                    // Check timeout
                                    if s.is_timed_out() {
                                        if let Some(ref timeout) = s.timeout {
                                            let _ = state
                                                .storage
                                                .scenarios
                                                .set_state(
                                                    &scenario_ref.name,
                                                    &timeout.target_state,
                                                )
                                                .await;
                                            timeout.target_state.clone()
                                        } else {
                                            s.current_state.clone()
                                        }
                                    } else {
                                        s.current_state.clone()
                                    }
                                }
                                _ => {
                                    // Auto-create scenario with "Started" state
                                    let new_scenario =
                                        mockpilot_core::scenario::Scenario::new(&scenario_ref.name);
                                    let _ = state
                                        .storage
                                        .scenarios
                                        .create_or_update(&new_scenario)
                                        .await;
                                    mockpilot_core::scenario::Scenario::STARTED.to_string()
                                }
                            };

                            if current_state != *required_state {
                                // State doesn't match: this is a near-miss, NOT a
                                // match. Convert to a partial result so it is never
                                // served and the journal stays consistent (an
                                // unmatched event must not carry is_exact = true).
                                let near_miss = MatchResult::partial(
                                    result.distance,
                                    format!(
                                        "Scenario '{}' requires state '{}' but current state is '{}'",
                                        scenario_ref.name, required_state, current_state
                                    ),
                                );
                                match best_match {
                                    Some((_, ref best_result))
                                        if best_result.distance <= near_miss.distance => {}
                                    _ => best_match = Some((stub.clone(), near_miss)),
                                }
                                continue; // Don't accept as exact match
                            }
                        }
                    }
                    best_match = Some((stub.clone(), result));
                    break; // Exact match found, stop searching
                }
                // Track closest near-miss for debugging
                if let Some((_, ref best_result)) = best_match {
                    if result.distance < best_result.distance {
                        best_match = Some((stub.clone(), result));
                    }
                } else {
                    best_match = Some((stub.clone(), result));
                }
            }
        }

        let recorded_request = RecordedRequest {
            method: method.to_string(),
            url: incoming.url,
            headers: incoming.headers,
            query_params: incoming.query_params,
            body: incoming.body,
        };

        match best_match {
            Some((mut stub, mut match_result)) if match_result.is_exact => {
                // Apply response delay BEFORE measuring duration so the journal
                // reflects client-perceived latency, not just match time (MP-045).
                if let Some(ref delay) = stub.response.delay {
                    apply_delay(delay).await;
                }
                // Preserve the existing client-facing fallback behaviour. A
                // rendering failure can still return a configured 2xx, so the
                // inspector also needs a safe explanation of what failed.
                let status = StatusCode::from_u16(stub.response.status).unwrap_or_else(|_| {
                    match_result.explanation = Some("Response error: Invalid HTTP status.".into());
                    StatusCode::OK
                });

                // `body_str` is the text form recorded in the journal; `body_bytes`
                // is what goes on the wire (Base64 is decoded to real binary).
                let (body_str, body_bytes): (String, Vec<u8>) = match &stub.response.body {
                    Some(ResponseBody::Literal(s)) => (s.clone(), s.clone().into_bytes()),
                    Some(ResponseBody::Json(v)) => {
                        let s = serde_json::to_string(v).unwrap_or_else(|e| {
                            tracing::warn!(
                                "JSON response serialize error for stub {}: {}",
                                stub.id,
                                e
                            );
                            match_result.explanation =
                                Some("Response error: JSON serialization failed.".into());
                            r#"{"error":"internal mock server error"}"#.to_string()
                        });
                        let bytes = s.clone().into_bytes();
                        (s, bytes)
                    }
                    Some(ResponseBody::Template(t)) => {
                        let template_ctx = TemplateEngine::build_context(
                            &recorded_request.method,
                            &recorded_request.url,
                            &recorded_request.headers,
                            &recorded_request.query_params,
                            recorded_request.body.as_deref(),
                        );
                        let s = state
                            .template_engine
                            .render(t, &template_ctx)
                            .unwrap_or_else(|e| {
                                // Log the full error server-side; return a generic
                                // body so template internals don't leak to clients.
                                tracing::warn!("Template render error for stub {}: {}", stub.id, e);
                                match_result.explanation =
                                    Some("Response error: Template rendering failed.".into());
                                r#"{"error":"internal mock server error"}"#.to_string()
                            });
                        let bytes = s.clone().into_bytes();
                        (s, bytes)
                    }
                    Some(ResponseBody::Base64(b)) => {
                        use base64::Engine;
                        match base64::engine::general_purpose::STANDARD.decode(b) {
                            Ok(bytes) => (b.clone(), bytes),
                            Err(e) => {
                                tracing::warn!(
                                    "Invalid base64 response body for stub {}: {}",
                                    stub.id,
                                    e
                                );
                                match_result.explanation =
                                    Some("Response error: Invalid Base64 body.".into());
                                (String::new(), Vec::new())
                            }
                        }
                    }
                    _ => (String::new(), Vec::new()),
                };

                // Build before journaling so an invalid header records the
                // actual 500 fallback instead of the configured mock response.
                let mut builder = axum::http::Response::builder().status(status);
                for (name, values) in &stub.response.headers {
                    for value in values {
                        builder = builder.header(name, value);
                    }
                }
                let (response, recorded) = match builder.body(Body::from(body_bytes)) {
                    Ok(response) => (
                        response,
                        RecordedResponse {
                            status: status.as_u16(),
                            // Keep the configured header casing in the journal.
                            headers: stub
                                .response
                                .headers
                                .iter()
                                .map(|(k, v)| (k.clone(), v.join(", ")))
                                .collect(),
                            body: Some(body_str),
                        },
                    ),
                    Err(_) => {
                        match_result.explanation =
                            Some("Response error: Invalid HTTP headers.".into());
                        let response = axum::http::Response::builder()
                            .status(StatusCode::INTERNAL_SERVER_ERROR)
                            .body(Body::from("Internal error"))
                            .unwrap();
                        let recorded = recorded_response(&response, "Internal error".into());
                        (response, recorded)
                    }
                };

                let event = ServeEvent::matched(
                    stub.id,
                    recorded_request,
                    recorded,
                    match_result,
                    start.elapsed().as_millis() as u64,
                );
                record_journal(&state, &event).await;

                // Transition scenario state if configured
                if let Some(ref scenario_ref) = stub.scenario {
                    if let Some(ref new_state) = scenario_ref.new_state {
                        let _ = state
                            .storage
                            .scenarios
                            .set_state(&scenario_ref.name, new_state)
                            .await;
                    }
                }

                // Record the hit so hit_count / last_hit_at reflect usage (MP-040).
                stub.record_hit();
                let _ = state.storage.stubs.update(&stub).await;

                response
            }
            _ => {
                // No match found — check if recording proxy is active
                let target = {
                    let recording = state.recording_state.read().await;
                    let filters = &recording.url_filters;
                    (recording.active
                        && (filters.is_empty() || filters.iter().any(|f| uri.path().contains(f))))
                    .then(|| recording.target_url.clone())
                };

                let proxy_result = if let Some(target_url) = &target {
                    proxy_to_target(
                        &state,
                        target_url,
                        &method,
                        &uri,
                        &headers,
                        &body,
                        &recorded_request,
                    )
                    .await
                } else {
                    None
                };

                let (response, body_text, result) =
                    if let Some((response, body_text)) = proxy_result {
                        (
                            response,
                            body_text,
                            MatchResult::no_match("Proxied to recording target"),
                        )
                    } else {
                        const NOT_FOUND: &str =
                            r#"{"status":"error","message":"No matching stub found"}"#;
                        let response = axum::http::Response::builder()
                            .status(StatusCode::NOT_FOUND)
                            .header("Content-Type", "application/json")
                            .body(Body::from(NOT_FOUND))
                            .unwrap();
                        let result = if target.is_some() {
                            MatchResult::no_match("Recording target request failed")
                        } else {
                            best_match.map(|(_, r)| r).unwrap_or_else(|| {
                                MatchResult::no_match("No candidate stubs for this request")
                            })
                        };
                        (response, NOT_FOUND.to_owned(), result)
                    };
                let mut event = ServeEvent::unmatched(recorded_request, result);
                let mut recorded = recorded_response(&response, body_text);
                if target.is_some() {
                    let processor = state.recording_processor.read().await;
                    processor.redact_journal_headers(&mut event.request, &mut recorded);
                }
                event.response = Some(recorded);
                event.duration_ms = Some(start.elapsed().as_millis() as u64);
                record_journal(&state, &event).await;
                response
            }
        }
    }
}

fn recorded_response(response: &axum::response::Response, body: String) -> RecordedResponse {
    RecordedResponse {
        status: response.status().as_u16(),
        headers: extract_headers(response.headers()),
        body: Some(body),
    }
}

/// Forward a request to the recording target URL and capture the interaction.
async fn proxy_to_target(
    state: &Arc<AppState>,
    target_url: &str,
    method: &Method,
    uri: &Uri,
    headers: &HeaderMap,
    body: &axum::body::Bytes,
    request: &RecordedRequest,
) -> Option<(axum::http::Response<Body>, String)> {
    let target = format!(
        "{}{}{}",
        target_url.trim_end_matches('/'),
        uri.path(),
        uri.query().map(|q| format!("?{}", q)).unwrap_or_default()
    );

    // Build reqwest request, forwarding all headers except Host
    let mut req_builder = match *method {
        Method::GET => state.http_client.get(&target),
        Method::POST => state.http_client.post(&target),
        Method::PUT => state.http_client.put(&target),
        Method::DELETE => state.http_client.delete(&target),
        Method::PATCH => state.http_client.patch(&target),
        Method::HEAD => state.http_client.head(&target),
        _ => state.http_client.request(method.clone(), &target),
    };

    for (name, value) in headers.iter() {
        if name.as_str().to_lowercase() != "host" {
            if let Ok(v) = value.to_str() {
                req_builder = req_builder.header(name.as_str(), v);
            }
        }
    }

    if !body.is_empty() {
        req_builder = req_builder.body(body.to_vec());
    }

    let response = match req_builder.send().await {
        Ok(resp) => resp,
        Err(e) => {
            tracing::warn!("Recording proxy error: {}", e);
            return None;
        }
    };

    // Capture response. Join multi-value headers (Set-Cookie, Link, Vary, ...)
    // with ", " instead of collecting straight into a map, which would keep only
    // the last value (mirrors the request-side fix in MP-029).
    let resp_status = response.status().as_u16();
    let resp_headers: HashMap<String, String> = {
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        for (k, v) in response.headers().iter() {
            map.entry(k.as_str().to_string())
                .or_default()
                .push(v.to_str().unwrap_or("").to_string());
        }
        map.into_iter().map(|(k, vs)| (k, vs.join(", "))).collect()
    };
    // Read the body as bytes so binary responses survive (MP-018). Keep a text
    // form for the journal/recorded stub: UTF-8 as-is, otherwise base64.
    let resp_bytes = response.bytes().await.unwrap_or_default();
    let (mut resp_body, is_binary) = match std::str::from_utf8(&resp_bytes) {
        Ok(s) => (s.to_string(), false),
        Err(_) => {
            use base64::Engine;
            (
                base64::engine::general_purpose::STANDARD.encode(&resp_bytes),
                true,
            )
        }
    };

    // Record the interaction
    let interaction = RecordedInteraction {
        request: request.clone(),
        response: RecordedResponse {
            status: resp_status,
            headers: resp_headers.clone(),
            body: Some(resp_body.clone()),
        },
        recorded_at: chrono::Utc::now(),
    };

    // Process interaction into a stub. Hold the processor lock ONLY for the
    // pure in-memory compute, never across the storage/router I/O below — that
    // previously serialized every proxied request and risked a lock deadlock.
    let stub_opt = {
        let mut processor = state.recording_processor.write().await;
        processor.process(&interaction)
    };
    if let Some(mut stub) = stub_opt {
        // For non-UTF8 upstream bodies, store the stub body as Base64 so it
        // round-trips correctly when replayed (MP-018).
        if is_binary {
            stub.response.body = Some(ResponseBody::Base64(resp_body.clone()));
        }
        // Store the generated stub and add it to the router incrementally
        // (O(depth)) rather than rebuilding the whole trie on every request.
        let _ = state.storage.stubs.insert(&stub).await;
        state.router.write().await.add_stub(&stub);
    }

    // Update recording state counter
    {
        let mut rec = state.recording_state.write().await;
        rec.interactions_captured += 1;
    }

    // Build response to return to client
    let status = StatusCode::from_u16(resp_status).unwrap_or(StatusCode::OK);
    let mut response_builder = axum::http::Response::builder().status(status);
    for (name, value) in &resp_headers {
        // Skip transfer-encoding since we're rebuilding the response
        if name.to_lowercase() != "transfer-encoding" {
            response_builder = response_builder.header(name, value);
        }
    }

    let response = response_builder
        .body(Body::from(resp_bytes))
        .unwrap_or_else(|_| {
            resp_body = "Proxy error".into();
            axum::http::Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(Body::from("Proxy error"))
                .unwrap()
        });
    Some((response, resp_body))
}

/// Write a journal event, then enforce the configured retention cap (MP-035).
/// Logs write failures rather than swallowing them.
async fn record_journal(state: &Arc<AppState>, event: &ServeEvent) {
    if let Err(e) = state.storage.journal.add(event).await {
        tracing::warn!("Failed to write journal entry: {}", e);
    }
    if state.journal_max_entries > 0 {
        let _ = state
            .storage
            .journal
            .evict_oldest(state.journal_max_entries)
            .await;
    }
}

fn extract_headers(headers: &HeaderMap) -> HashMap<String, String> {
    // A header name can appear multiple times (Accept, Set-Cookie, Link, ...).
    // Collecting straight into a HashMap would keep only the last value; instead
    // join repeated values with ", " per RFC 7230 §3.2.2.
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for (k, v) in headers.iter() {
        map.entry(k.as_str().to_lowercase())
            .or_default()
            .push(v.to_str().unwrap_or("").to_string());
    }
    map.into_iter().map(|(k, vs)| (k, vs.join(", "))).collect()
}

fn extract_query_params(uri: &Uri) -> HashMap<String, String> {
    // Percent-decode (and handle '+' as space) so a stub matching "John Doe"
    // matches a request with "?name=John%20Doe" or "?name=John+Doe".
    uri.query()
        .map(|q| {
            url::form_urlencoded::parse(q.as_bytes())
                .into_owned()
                .collect()
        })
        .unwrap_or_default()
}

fn extract_cookies(headers: &HeaderMap) -> HashMap<String, String> {
    headers
        .get_all("cookie")
        .iter()
        .flat_map(|v| v.to_str().unwrap_or("").split("; "))
        .filter_map(|cookie| {
            let mut parts = cookie.splitn(2, '=');
            Some((parts.next()?.to_string(), parts.next()?.to_string()))
        })
        .collect()
}

async fn apply_delay(delay: &mockpilot_core::stub::DelaySpec) {
    use mockpilot_core::stub::DelaySpec;
    let ms = match delay {
        DelaySpec::Fixed { milliseconds } => *milliseconds,
        DelaySpec::Uniform { lower, upper } => {
            use rand::Rng;
            let mut rng = rand::rng();
            rng.random_range(*lower..=*upper)
        }
        _ => 0,
    };
    if ms > 0 {
        tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use axum::extract::State;
    use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri};
    use axum::response::IntoResponse;
    use mockpilot_core::matching::{HttpMethod, RequestPattern, StubRouter, UrlPattern};

    use mockpilot_core::recording::{RecordingProcessor, RecordingState};
    use mockpilot_core::stub::{ResponseBody, ResponseDefinition, StubMapping};
    use mockpilot_core::template::TemplateEngine;
    use mockpilot_storage::memory::create_memory_storage;

    fn make_request_pattern(method: Option<HttpMethod>, url: UrlPattern) -> RequestPattern {
        RequestPattern {
            method,
            url,
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        }
    }

    async fn make_state() -> Arc<AppState> {
        Arc::new(AppState {
            storage: Arc::new(create_memory_storage()),
            router: Arc::new(RwLock::new(StubRouter::new())),
            template_engine: Arc::new(TemplateEngine::new()),
            recording_state: Arc::new(RwLock::new(RecordingState {
                active: false,
                target_url: String::new(),
                started_at: None,
                interactions_captured: 0,
                url_filters: vec![],
            })),
            recording_processor: Arc::new(RwLock::new(RecordingProcessor::new(vec![], true))),
            http_client: reqwest::Client::new(),
            journal_max_entries: 10_000,
        })
    }

    // ── Utility function tests ──

    #[test]
    fn test_extract_headers() {
        let mut headers = HeaderMap::new();
        headers.insert("Content-Type", HeaderValue::from_static("application/json"));
        headers.insert("Accept", HeaderValue::from_static("text/html"));

        let extracted = extract_headers(&headers);
        assert_eq!(extracted.get("content-type").unwrap(), "application/json");
        assert_eq!(extracted.get("accept").unwrap(), "text/html");
    }

    #[test]
    fn test_extract_query_params() {
        let uri: Uri = "/test?foo=bar&baz=qux".parse().unwrap();
        let params = extract_query_params(&uri);
        assert_eq!(params.get("foo").unwrap(), "bar");
        assert_eq!(params.get("baz").unwrap(), "qux");
    }

    #[test]
    fn test_extract_cookies() {
        let mut headers = HeaderMap::new();
        headers.insert("cookie", HeaderValue::from_static("session=abc; token=xyz"));

        let cookies = extract_cookies(&headers);
        assert_eq!(cookies.len(), 2);
        assert_eq!(cookies.get("session").unwrap(), "abc");
        assert_eq!(cookies.get("token").unwrap(), "xyz");
    }

    // ── Handler tests ──

    #[tokio::test]
    async fn test_no_match_returns_404() {
        let state = make_state().await;
        let response = HttpHandler::handle_request(
            State(state),
            Method::GET,
            "/nonexistent".parse::<Uri>().unwrap(),
            HeaderMap::new(),
            axum::body::Bytes::new(),
        )
        .await
        .into_response();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    async fn insert_stub(state: &Arc<AppState>, stub: &StubMapping) {
        state.storage.stubs.insert(stub).await.unwrap();
        state.router.write().await.add_stub(stub);
    }

    #[tokio::test]
    async fn test_stub_match_returns_response() {
        let state = make_state().await;
        let request_pattern = make_request_pattern(
            Some(HttpMethod::Get),
            UrlPattern::UrlPath("/api/hello".to_string()),
        );
        let response_def = ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Literal("Hello!".to_string())),
            ..Default::default()
        };
        let stub = StubMapping::new(request_pattern, response_def);
        insert_stub(&state, &stub).await;

        let response = HttpHandler::handle_request(
            State(state),
            Method::GET,
            "/api/hello".parse::<Uri>().unwrap(),
            HeaderMap::new(),
            axum::body::Bytes::new(),
        )
        .await
        .into_response();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(String::from_utf8(body.to_vec()).unwrap(), "Hello!");
    }

    #[tokio::test]
    async fn test_stub_match_with_json_body() {
        let state = make_state().await;
        let request_pattern = make_request_pattern(
            Some(HttpMethod::Get),
            UrlPattern::UrlPath("/api/data".to_string()),
        );
        let json_body = serde_json::json!({"key": "value", "count": 42});
        let mut headers_map = HashMap::new();
        headers_map.insert(
            "Content-Type".to_string(),
            vec!["application/json".to_string()],
        );
        let response_def = ResponseDefinition {
            status: 200,
            headers: headers_map,
            body: Some(ResponseBody::Json(json_body.clone())),
            ..Default::default()
        };
        let stub = StubMapping::new(request_pattern, response_def);
        insert_stub(&state, &stub).await;

        let response = HttpHandler::handle_request(
            State(state),
            Method::GET,
            "/api/data".parse::<Uri>().unwrap(),
            HeaderMap::new(),
            axum::body::Bytes::new(),
        )
        .await
        .into_response();

        assert_eq!(response.status(), StatusCode::OK);
        let ct = response
            .headers()
            .get("Content-Type")
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(ct, "application/json");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let parsed: serde_json::Value =
            serde_json::from_slice(&body).expect("response should be valid JSON");
        assert_eq!(parsed["key"], "value");
        assert_eq!(parsed["count"], 42);
    }

    #[tokio::test]
    async fn test_stub_match_records_journal() {
        let state = make_state().await;
        let request_pattern = make_request_pattern(
            Some(HttpMethod::Get),
            UrlPattern::UrlPath("/api/journal-test".to_string()),
        );
        let response_def = ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Literal("ok".to_string())),
            ..Default::default()
        };
        let stub = StubMapping::new(request_pattern, response_def);
        insert_stub(&state, &stub).await;

        let _response = HttpHandler::handle_request(
            State(state.clone()),
            Method::GET,
            "/api/journal-test".parse::<Uri>().unwrap(),
            HeaderMap::new(),
            axum::body::Bytes::new(),
        )
        .await;

        let count = state.storage.journal.count().await.unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn test_unmatched_request_records_journal() {
        let state = make_state().await;

        let _response = HttpHandler::handle_request(
            State(state.clone()),
            Method::GET,
            "/api/does-not-exist".parse::<Uri>().unwrap(),
            HeaderMap::new(),
            axum::body::Bytes::new(),
        )
        .await;

        let count = state.storage.journal.count().await.unwrap();
        assert_eq!(count, 1);
        let events = state.storage.journal.get_recent(1, 0).await.unwrap();
        assert_eq!(events.len(), 1);
        assert!(!events[0].was_matched);
    }

    #[tokio::test]
    async fn test_journal_eviction_enforces_max_entries() {
        // State with a tiny retention cap (MP-035).
        let state = Arc::new(AppState {
            storage: Arc::new(create_memory_storage()),
            router: Arc::new(RwLock::new(StubRouter::new())),
            template_engine: Arc::new(TemplateEngine::new()),
            recording_state: Arc::new(RwLock::new(RecordingState {
                active: false,
                target_url: String::new(),
                started_at: None,
                interactions_captured: 0,
                url_filters: vec![],
            })),
            recording_processor: Arc::new(RwLock::new(RecordingProcessor::new(vec![], true))),
            http_client: reqwest::Client::new(),
            journal_max_entries: 3,
        });

        for i in 0..6 {
            let _ = HttpHandler::handle_request(
                State(state.clone()),
                Method::GET,
                format!("/x/{}", i).parse::<Uri>().unwrap(),
                HeaderMap::new(),
                axum::body::Bytes::new(),
            )
            .await;
        }

        let count = state.storage.journal.count().await.unwrap();
        assert!(count <= 3, "journal should be capped at 3, got {}", count);
    }

    #[tokio::test]
    async fn test_graphql_routes_to_matching_stub_else_falls_through() {
        use mockpilot_core::stub::graphql::GraphqlStub;
        use mockpilot_core::stub::{ResponseBody, ResponseDefinition};

        let state = make_state().await;
        let mut headers = HeaderMap::new();
        headers.insert("content-type", HeaderValue::from_static("application/json"));
        let body = axum::body::Bytes::from(r#"{"query": "{ users { id } }"}"#);

        // No GraphQL stub (and no HTTP stub) -> falls through to normal matching,
        // which 404s. The old behavior always returned a GraphQL error here.
        let response = HttpHandler::handle_request(
            State(state.clone()),
            Method::POST,
            "/graphql".parse::<Uri>().unwrap(),
            headers.clone(),
            body.clone(),
        )
        .await
        .into_response();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        // Add a matching GraphQL stub -> the request is now routed to it, even
        // at a non-/graphql path.
        let gql = GraphqlStub::new(ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Json(
                serde_json::json!({"data": {"users": []}}),
            )),
            ..Default::default()
        });
        state.storage.graphql_stubs.insert(&gql).await.unwrap();

        let response = HttpHandler::handle_request(
            State(state.clone()),
            Method::POST,
            "/api/graphql".parse::<Uri>().unwrap(),
            headers,
            body,
        )
        .await
        .into_response();
        assert_eq!(response.status(), StatusCode::OK);
        let ct = response
            .headers()
            .get("Content-Type")
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(ct, "application/json");
    }

    #[tokio::test]
    async fn test_response_headers() {
        let state = make_state().await;
        let request_pattern = make_request_pattern(
            Some(HttpMethod::Get),
            UrlPattern::UrlPath("/api/with-headers".to_string()),
        );
        let mut resp_headers = HashMap::new();
        resp_headers.insert(
            "X-Custom-Header".to_string(),
            vec!["custom-value".to_string()],
        );
        resp_headers.insert(
            "X-Another".to_string(),
            vec!["one".to_string(), "two".to_string()],
        );
        let response_def = ResponseDefinition {
            status: 200,
            headers: resp_headers,
            body: Some(ResponseBody::Literal("headers test".to_string())),
            ..Default::default()
        };
        let stub = StubMapping::new(request_pattern, response_def);
        insert_stub(&state, &stub).await;

        let response = HttpHandler::handle_request(
            State(state),
            Method::GET,
            "/api/with-headers".parse::<Uri>().unwrap(),
            HeaderMap::new(),
            axum::body::Bytes::new(),
        )
        .await
        .into_response();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get("X-Custom-Header")
                .unwrap()
                .to_str()
                .unwrap(),
            "custom-value"
        );
        // Multi-value header: axum stores them as separate entries
        let another_values: Vec<&str> = response
            .headers()
            .get_all("X-Another")
            .iter()
            .map(|v| v.to_str().unwrap())
            .collect();
        assert!(another_values.contains(&"one"));
        assert!(another_values.contains(&"two"));
    }

    #[tokio::test]
    async fn test_template_response() {
        let state = make_state().await;
        let request_pattern = make_request_pattern(
            Some(HttpMethod::Get),
            UrlPattern::UrlPath("/api/template".to_string()),
        );
        let response_def = ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Template(
                "Hello {{request.method}}".to_string(),
            )),
            ..Default::default()
        };
        let stub = StubMapping::new(request_pattern, response_def);
        insert_stub(&state, &stub).await;

        let response = HttpHandler::handle_request(
            State(state),
            Method::GET,
            "/api/template".parse::<Uri>().unwrap(),
            HeaderMap::new(),
            axum::body::Bytes::new(),
        )
        .await
        .into_response();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body_str = String::from_utf8(body.to_vec()).unwrap();
        assert!(
            body_str.contains("Hello GET"),
            "Expected body to contain 'Hello GET', got: {}",
            body_str
        );
    }

    #[tokio::test]
    async fn test_base64_response_body_served_as_binary() {
        use base64::Engine;
        let state = make_state().await;
        let raw: Vec<u8> = vec![0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x01, 0xFF];
        let b64 = base64::engine::general_purpose::STANDARD.encode(&raw);
        let request_pattern = make_request_pattern(
            Some(HttpMethod::Get),
            UrlPattern::UrlPath("/binary".to_string()),
        );
        let response_def = ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Base64(b64)),
            ..Default::default()
        };
        let stub = StubMapping::new(request_pattern, response_def);
        insert_stub(&state, &stub).await;

        let response = HttpHandler::handle_request(
            State(state),
            Method::GET,
            "/binary".parse::<Uri>().unwrap(),
            HeaderMap::new(),
            axum::body::Bytes::new(),
        )
        .await
        .into_response();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(body.to_vec(), raw, "base64 body should decode to raw bytes");
    }

    // ── Edge-case tests ──

    #[tokio::test]
    async fn test_large_request_body() {
        let state = make_state().await;
        let request_pattern = make_request_pattern(
            Some(HttpMethod::Post),
            UrlPattern::UrlPath("/api/data".to_string()),
        );
        let response_def = ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Literal("accepted".to_string())),
            ..Default::default()
        };
        let stub = StubMapping::new(request_pattern, response_def);
        insert_stub(&state, &stub).await;

        // 1 MB body
        let large_body = "x".repeat(1_000_000);
        let response = HttpHandler::handle_request(
            State(state.clone()),
            Method::POST,
            "/api/data".parse::<Uri>().unwrap(),
            HeaderMap::new(),
            axum::body::Bytes::from(large_body),
        )
        .await
        .into_response();

        assert_eq!(response.status(), StatusCode::OK);
        let body_bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(String::from_utf8(body_bytes.to_vec()).unwrap(), "accepted");

        // Verify journal recorded the request
        let count = state.storage.journal.count().await.unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn test_many_headers() {
        let mut headers = HeaderMap::new();
        for i in 0..100 {
            let name: axum::http::HeaderName = format!("x-header-{}", i).parse().unwrap();
            let value = HeaderValue::from_str(&format!("value-{}", i)).unwrap();
            headers.insert(name, value);
        }

        let extracted = extract_headers(&headers);
        assert_eq!(extracted.len(), 100);
        for i in 0..100 {
            let key = format!("x-header-{}", i);
            assert_eq!(
                extracted.get(&key).unwrap(),
                &format!("value-{}", i),
                "Header {} mismatch",
                key
            );
        }
    }

    #[test]
    fn test_query_params_are_url_decoded() {
        // '+' and %XX are decoded so stub matching sees the real values (MP-028).
        let uri: Uri = "/test?key=hello+world&encoded=%20value&name=John%20Doe"
            .parse()
            .unwrap();
        let params = extract_query_params(&uri);
        assert_eq!(params.get("key").unwrap(), "hello world");
        assert_eq!(params.get("encoded").unwrap(), " value");
        assert_eq!(params.get("name").unwrap(), "John Doe");
    }

    #[test]
    fn test_empty_cookie_header() {
        let mut headers = HeaderMap::new();
        headers.insert("cookie", HeaderValue::from_static(""));

        let cookies = extract_cookies(&headers);
        assert!(
            cookies.is_empty(),
            "Expected empty cookies map, got: {:?}",
            cookies
        );
    }

    #[tokio::test]
    async fn test_multiple_stubs_same_path_priority() {
        let state = make_state().await;

        // Stub with priority 10 (lower priority)
        let request_pattern_low = make_request_pattern(
            Some(HttpMethod::Get),
            UrlPattern::UrlPath("/api/data".to_string()),
        );
        let response_low = ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Literal("low-priority".to_string())),
            ..Default::default()
        };
        let mut stub_low = StubMapping::new(request_pattern_low, response_low);
        stub_low.priority = 10;
        insert_stub(&state, &stub_low).await;

        // Stub with priority 1 (higher priority)
        let request_pattern_high = make_request_pattern(
            Some(HttpMethod::Get),
            UrlPattern::UrlPath("/api/data".to_string()),
        );
        let response_high = ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Literal("high-priority".to_string())),
            ..Default::default()
        };
        let mut stub_high = StubMapping::new(request_pattern_high, response_high);
        stub_high.priority = 1;
        insert_stub(&state, &stub_high).await;

        let response = HttpHandler::handle_request(
            State(state),
            Method::GET,
            "/api/data".parse::<Uri>().unwrap(),
            HeaderMap::new(),
            axum::body::Bytes::new(),
        )
        .await
        .into_response();

        assert_eq!(response.status(), StatusCode::OK);
        let body_bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body_str = String::from_utf8(body_bytes.to_vec()).unwrap();
        assert_eq!(
            body_str, "high-priority",
            "Priority-1 stub should win over priority-10"
        );
    }
}
