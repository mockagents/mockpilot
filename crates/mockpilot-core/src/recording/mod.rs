use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::journal::{RecordedRequest, RecordedResponse};
use crate::matching::request_matcher::{HttpMethod, RequestPattern, UrlPattern};
use crate::matching::StringPattern;
use crate::stub::{ResponseBody, ResponseDefinition, StubMapping};

/// Recording state managed by the server.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingState {
    pub active: bool,
    pub target_url: String,
    pub started_at: Option<DateTime<Utc>>,
    pub interactions_captured: u64,
    pub url_filters: Vec<String>,
}

impl RecordingState {
    pub fn new(target_url: &str) -> Self {
        Self {
            active: true,
            target_url: target_url.to_string(),
            started_at: Some(Utc::now()),
            interactions_captured: 0,
            url_filters: vec![],
        }
    }

    pub fn stopped() -> Self {
        Self {
            active: false,
            target_url: String::new(),
            started_at: None,
            interactions_captured: 0,
            url_filters: vec![],
        }
    }
}

/// A recorded interaction (request + response from real API).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedInteraction {
    pub request: RecordedRequest,
    pub response: RecordedResponse,
    pub recorded_at: DateTime<Utc>,
}

/// Smart recording features that WireMock lacks.
pub struct RecordingProcessor {
    /// Base redaction list from server config.
    sensitive_headers: HashSet<String>,
    /// Per-recording-session redaction list supplied by `POST /recording/start`.
    session_sensitive_headers: HashSet<String>,
    auto_deduplicate: bool,
    seen_signatures: HashSet<String>,
}

impl RecordingProcessor {
    pub fn new(sensitive_headers: Vec<String>, auto_deduplicate: bool) -> Self {
        Self {
            sensitive_headers: sensitive_headers
                .into_iter()
                .map(|h| h.to_lowercase())
                .collect(),
            session_sensitive_headers: HashSet::new(),
            auto_deduplicate,
            seen_signatures: HashSet::new(),
        }
    }

    /// Add a caller-supplied sensitive header for the current recording session.
    pub fn add_sensitive_header(&mut self, header: &str) {
        self.session_sensitive_headers.insert(header.to_lowercase());
    }

    /// Clear caller-supplied session headers (called when recording stops).
    pub fn clear_session_sensitive_headers(&mut self) {
        self.session_sensitive_headers.clear();
    }

    /// Whether a header name should be redacted from recorded stubs.
    fn is_sensitive(&self, header: &str) -> bool {
        let lower = header.to_lowercase();
        self.sensitive_headers.contains(&lower) || self.session_sensitive_headers.contains(&lower)
    }

    /// Apply recording-session exclusions to journal copies only. The proxied
    /// HTTP response sent to the client must keep its original headers.
    pub fn redact_journal_headers(
        &self,
        request: &mut RecordedRequest,
        response: &mut RecordedResponse,
    ) {
        let keep = |name: &String, _: &mut String| {
            !self.is_sensitive(name)
                && !matches!(
                    name.to_ascii_lowercase().as_str(),
                    "authorization" | "proxy-authorization" | "x-api-key" | "cookie" | "set-cookie"
                )
        };
        request.headers.retain(keep);
        response.headers.retain(keep);
    }

    /// Convert a recorded interaction into a StubMapping.
    /// Applies smart processing: dedup, sanitize sensitive headers, etc.
    pub fn process(&mut self, interaction: &RecordedInteraction) -> Option<StubMapping> {
        // Deduplication: skip if we've seen this method+path+body combo
        if self.auto_deduplicate {
            let signature = self.compute_signature(&interaction.request);
            if self.seen_signatures.contains(&signature) {
                return None; // Duplicate, skip
            }
            self.seen_signatures.insert(signature);
        }

        // Build request pattern
        let mut headers = HashMap::new();
        for (key, value) in &interaction.request.headers {
            // Skip sensitive headers
            if self.is_sensitive(key) {
                continue;
            }
            // Skip common headers that vary between requests
            if is_volatile_header(key) {
                continue;
            }
            headers.insert(key.clone(), StringPattern::EqualTo(value.clone()));
        }

        let request = RequestPattern {
            method: Some(
                interaction
                    .request
                    .method
                    .parse()
                    .unwrap_or(HttpMethod::Any),
            ),
            url: UrlPattern::UrlPath(
                interaction
                    .request
                    .url
                    .split('?')
                    .next()
                    .unwrap_or(&interaction.request.url)
                    .to_string(),
            ),
            headers,
            query_params: interaction
                .request
                .query_params
                .iter()
                .map(|(k, v)| (k.clone(), StringPattern::EqualTo(v.clone())))
                .collect(),
            cookies: HashMap::new(),
            body_patterns: Self::create_body_patterns(&interaction.request.body),
            path_params: HashMap::new(),
        };

        // Build response with sanitized headers
        let mut resp_headers = HashMap::new();
        for (key, value) in &interaction.response.headers {
            if !is_volatile_response_header(key) {
                resp_headers.insert(key.clone(), vec![value.clone()]);
            }
        }

        let body = interaction.response.body.as_ref().map(|b| {
            // Try to parse as JSON for pretty formatting
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(b) {
                ResponseBody::Json(json)
            } else {
                ResponseBody::Literal(b.clone())
            }
        });

        let response = ResponseDefinition {
            status: interaction.response.status,
            status_message: None,
            headers: resp_headers,
            body,
            delay: None,
            fault: None,
            transformers: vec![],
            proxy_base_url: None,
        };

        let mut stub = StubMapping::new(request, response);
        stub.name = Some(format!(
            "Recorded: {} {}",
            interaction.request.method,
            interaction
                .request
                .url
                .split('?')
                .next()
                .unwrap_or(&interaction.request.url)
        ));
        Some(stub)
    }

    fn compute_signature(&self, request: &RecordedRequest) -> String {
        let path = request.url.split('?').next().unwrap_or(&request.url);
        let body_hash = request
            .body
            .as_ref()
            .map(|b| format!("{:x}", simple_hash(b.as_bytes())))
            .unwrap_or_default();
        format!("{}:{}:{}", request.method, path, body_hash)
    }

    fn create_body_patterns(body: &Option<String>) -> Vec<StringPattern> {
        match body {
            Some(b) if !b.is_empty() => {
                // Try JSON matching for JSON bodies
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(b) {
                    vec![StringPattern::EqualToJson {
                        json,
                        ignore_extra_elements: true,
                        ignore_array_order: false,
                    }]
                } else {
                    vec![StringPattern::EqualTo(b.clone())]
                }
            }
            _ => vec![],
        }
    }

    pub fn reset(&mut self) {
        self.seen_signatures.clear();
    }
}

/// Simple hash function for deduplication (not cryptographic).
fn simple_hash(data: &[u8]) -> u64 {
    let mut hash: u64 = 5381;
    for &byte in data {
        hash = hash.wrapping_mul(33).wrapping_add(byte as u64);
    }
    hash
}

/// Headers that vary between requests and shouldn't be part of matching.
fn is_volatile_header(name: &str) -> bool {
    let lower = name.to_lowercase();
    matches!(
        lower.as_str(),
        "date"
            | "user-agent"
            | "accept-encoding"
            | "connection"
            | "host"
            | "content-length"
            | "x-request-id"
            | "x-correlation-id"
            | "traceparent"
            | "x-forwarded-for"
            | "x-forwarded-proto"
    )
}

/// Response headers that shouldn't be recorded.
fn is_volatile_response_header(name: &str) -> bool {
    let lower = name.to_lowercase();
    matches!(
        lower.as_str(),
        "date"
            | "server"
            | "x-request-id"
            | "x-correlation-id"
            | "transfer-encoding"
            | "connection"
            | "keep-alive"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_interaction(
        method: &str,
        url: &str,
        body: Option<&str>,
        status: u16,
    ) -> RecordedInteraction {
        RecordedInteraction {
            request: RecordedRequest {
                method: method.to_string(),
                url: url.to_string(),
                headers: {
                    let mut h = HashMap::new();
                    h.insert("content-type".to_string(), "application/json".to_string());
                    h.insert(
                        "authorization".to_string(),
                        "Bearer secret-token".to_string(),
                    );
                    h
                },
                query_params: HashMap::new(),
                body: body.map(|s| s.to_string()),
            },
            response: RecordedResponse {
                status,
                headers: {
                    let mut h = HashMap::new();
                    h.insert("content-type".to_string(), "application/json".to_string());
                    h
                },
                body: Some(r#"{"id": 1, "name": "test"}"#.to_string()),
            },
            recorded_at: Utc::now(),
        }
    }

    #[test]
    fn process_filters_sensitive_headers() {
        let mut processor = RecordingProcessor::new(vec!["Authorization".to_string()], false);
        let interaction = make_interaction("GET", "/api/users", None, 200);
        let stub = processor.process(&interaction).unwrap();

        // Authorization should be filtered out
        assert!(!stub.request.headers.contains_key("authorization"));
        // Content-Type should remain
        assert!(stub.request.headers.contains_key("content-type"));
    }

    #[test]
    fn deduplication_skips_repeated_requests() {
        let mut processor = RecordingProcessor::new(vec![], true);

        let interaction1 = make_interaction("GET", "/api/users", None, 200);
        let interaction2 = make_interaction("GET", "/api/users", None, 200);

        assert!(processor.process(&interaction1).is_some());
        assert!(processor.process(&interaction2).is_none()); // Duplicate
    }

    #[test]
    fn different_bodies_are_not_duplicates() {
        let mut processor = RecordingProcessor::new(vec![], true);

        let interaction1 = make_interaction("POST", "/api/users", Some(r#"{"name":"Alice"}"#), 201);
        let interaction2 = make_interaction("POST", "/api/users", Some(r#"{"name":"Bob"}"#), 201);

        assert!(processor.process(&interaction1).is_some());
        assert!(processor.process(&interaction2).is_some()); // Different body
    }

    #[test]
    fn json_body_uses_json_matching() {
        let mut processor = RecordingProcessor::new(vec![], false);
        let interaction = make_interaction(
            "POST",
            "/api/users",
            Some(r#"{"name":"John","age":30}"#),
            201,
        );
        let stub = processor.process(&interaction).unwrap();

        assert_eq!(stub.request.body_patterns.len(), 1);
        matches!(
            &stub.request.body_patterns[0],
            StringPattern::EqualToJson { .. }
        );
    }

    #[test]
    fn response_body_parsed_as_json() {
        let mut processor = RecordingProcessor::new(vec![], false);
        let interaction = make_interaction("GET", "/api/users", None, 200);
        let stub = processor.process(&interaction).unwrap();

        assert!(matches!(&stub.response.body, Some(ResponseBody::Json(_))));
    }

    #[test]
    fn stub_name_includes_method_and_path() {
        let mut processor = RecordingProcessor::new(vec![], false);
        let interaction = make_interaction("GET", "/api/users?page=1", None, 200);
        let stub = processor.process(&interaction).unwrap();

        assert_eq!(stub.name.as_deref(), Some("Recorded: GET /api/users"));
    }

    #[test]
    fn test_process_empty_response_body() {
        let mut processor = RecordingProcessor::new(vec![], false);
        let mut interaction = make_interaction("GET", "/api/empty", None, 204);
        interaction.response.body = Some("".to_string());

        let stub = processor.process(&interaction).unwrap();
        // Empty string is not valid JSON, so it becomes a Literal
        match &stub.response.body {
            Some(ResponseBody::Literal(s)) => assert_eq!(s, ""),
            other => panic!("Expected Literal(\"\"), got {:?}", other),
        }
    }

    #[test]
    fn test_process_html_response_as_literal() {
        let mut processor = RecordingProcessor::new(vec![], false);
        let mut interaction = make_interaction("GET", "/page", None, 200);
        interaction.response.body = Some("<html><body>Hello</body></html>".to_string());

        let stub = processor.process(&interaction).unwrap();
        // HTML is not valid JSON, so it should be stored as Literal
        match &stub.response.body {
            Some(ResponseBody::Literal(s)) => {
                assert_eq!(s, "<html><body>Hello</body></html>");
            }
            other => panic!("Expected Literal with HTML content, got {:?}", other),
        }
    }

    #[test]
    fn test_dedup_reset_allows_reprocessing() {
        let mut processor = RecordingProcessor::new(vec![], true);
        let interaction = make_interaction("GET", "/api/users", None, 200);

        // First time: succeeds
        assert!(processor.process(&interaction).is_some());
        // Second time: dedup blocks it
        assert!(processor.process(&interaction).is_none());
        // After reset: succeeds again
        processor.reset();
        assert!(processor.process(&interaction).is_some());
    }

    #[test]
    fn test_process_with_query_params() {
        let mut processor = RecordingProcessor::new(vec![], false);
        let mut interaction = make_interaction("GET", "/api/users?page=1&limit=10", None, 200);
        interaction.request.query_params = {
            let mut qp = HashMap::new();
            qp.insert("page".to_string(), "1".to_string());
            qp.insert("limit".to_string(), "10".to_string());
            qp
        };

        let stub = processor.process(&interaction).unwrap();
        // The URL path in the stub should strip query params
        match &stub.request.url {
            UrlPattern::UrlPath(path) => assert_eq!(path, "/api/users"),
            other => panic!("Expected UrlPath, got {:?}", other),
        }
        // Query params should be captured separately
        assert!(stub.request.query_params.contains_key("page"));
        assert!(stub.request.query_params.contains_key("limit"));
        // Verify the patterns match the expected values
        let page_pattern = stub.request.query_params.get("page").unwrap();
        assert!(page_pattern.matches(Some("1")).is_exact);
        assert!(!page_pattern.matches(Some("2")).is_exact);
        let limit_pattern = stub.request.query_params.get("limit").unwrap();
        assert!(limit_pattern.matches(Some("10")).is_exact);
        assert!(!limit_pattern.matches(Some("20")).is_exact);
    }
}
