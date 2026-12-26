use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::matching::RequestPattern;

pub type StubId = Uuid;

/// A stub mapping pairs a request pattern (what to match) with a response
/// definition (what to return). This is the central data type of MockPilot.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StubMapping {
    // Omitted identifiers in create/import requests are assigned by the admin
    // handler. Explicit identifiers remain supported for export/import round trips.
    #[serde(default)]
    pub id: StubId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default = "default_priority")]
    pub priority: i32,
    pub request: RequestPattern,
    pub response: ResponseDefinition,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<ScenarioRef>,
    #[serde(default)]
    pub metadata: HashMap<String, serde_json::Value>,
    #[serde(default = "default_true")]
    pub persistent: bool,
    #[serde(default)]
    pub insertion_index: u64,
    #[serde(default)]
    pub hit_count: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_hit_at: Option<DateTime<Utc>>,
    #[serde(default = "Utc::now")]
    pub created_at: DateTime<Utc>,
    #[serde(default = "Utc::now")]
    pub updated_at: DateTime<Utc>,
}

fn default_priority() -> i32 {
    5
}

fn default_true() -> bool {
    true
}

impl StubMapping {
    pub fn new(request: RequestPattern, response: ResponseDefinition) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name: None,
            priority: 5,
            request,
            response,
            scenario: None,
            metadata: HashMap::new(),
            persistent: true,
            insertion_index: 0,
            hit_count: 0,
            last_hit_at: None,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn record_hit(&mut self) {
        self.hit_count += 1;
        self.last_hit_at = Some(Utc::now());
    }
}

/// Links a stub to a scenario for stateful behavior.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioRef {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_state: Option<String>,
}

/// Defines the HTTP response to return when a stub matches.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseDefinition {
    #[serde(default = "default_status")]
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_message: Option<String>,
    #[serde(default)]
    pub headers: HashMap<String, Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<ResponseBody>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay: Option<DelaySpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault: Option<FaultType>,
    #[serde(default)]
    pub transformers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_base_url: Option<String>,
}

fn default_status() -> u16 {
    200
}

impl ResponseDefinition {
    /// Names of all response features that are accepted by the API but not
    /// actually honored when serving. Lets the admin API reject such stubs at
    /// creation instead of silently returning an empty body / zero delay at
    /// serve time, while letting updates grandfather features a stored stub
    /// already carries from before validation was added.
    pub fn unsupported_features(&self) -> Vec<&'static str> {
        let mut features = Vec::new();
        if matches!(self.body, Some(ResponseBody::File(_))) {
            features.push("ResponseBody::File");
        }
        // Fault injection and per-stub proxying are accepted by the data model
        // but not applied at serve time — reject rather than silently ignore
        // (MP-010), consistent with the unimplemented body/delay variants.
        if self.fault.is_some() {
            features.push("fault (fault injection)");
        }
        if self.proxy_base_url.is_some() {
            features.push("proxy_base_url");
        }
        match self.delay {
            Some(DelaySpec::LogNormal { .. }) => features.push("DelaySpec::LogNormal"),
            Some(DelaySpec::ChunkedDribble { .. }) => features.push("DelaySpec::ChunkedDribble"),
            _ => {}
        }
        features
    }

    /// First entry of [`Self::unsupported_features`], or `None` if everything
    /// is supported.
    pub fn first_unsupported(&self) -> Option<&'static str> {
        self.unsupported_features().first().copied()
    }
}

impl Default for ResponseDefinition {
    fn default() -> Self {
        Self {
            status: 200,
            status_message: None,
            headers: HashMap::new(),
            body: None,
            delay: None,
            fault: None,
            transformers: vec![],
            proxy_base_url: None,
        }
    }
}

/// Response body variants.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum ResponseBody {
    /// Literal string body
    Literal(String),
    /// Base64-encoded binary body
    Base64(String),
    /// Path to a body file
    File(String),
    /// Handlebars template string
    Template(String),
    /// JSON value (will be serialized)
    Json(serde_json::Value),
}

/// Response delay specification.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DelaySpec {
    /// Fixed delay in milliseconds
    Fixed { milliseconds: u64 },
    /// Uniform random delay between lower and upper bounds
    Uniform { lower: u64, upper: u64 },
    /// Log-normal distribution delay
    LogNormal { median: f64, sigma: f64 },
    /// Chunked dribble delay (slow response body)
    ChunkedDribble {
        total_duration_ms: u64,
        chunk_count: u32,
    },
}

/// Fault injection types.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FaultType {
    EmptyResponse,
    MalformedResponse,
    ConnectionReset,
    RandomData { length: usize },
}

impl StubMapping {
    pub fn status(&self) -> u16 {
        self.response.status
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matching::{HttpMethod, UrlPattern};

    #[test]
    fn create_stub_mapping() {
        let request = RequestPattern {
            method: Some(HttpMethod::Get),
            url: UrlPattern::UrlPath("/api/hello".to_string()),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        };

        let response = ResponseDefinition {
            status: 200,
            body: Some(ResponseBody::Literal("Hello, World!".to_string())),
            ..Default::default()
        };

        let stub = StubMapping::new(request, response);
        assert_eq!(stub.priority, 5);
        assert_eq!(stub.hit_count, 0);
        assert!(stub.persistent);
    }

    #[test]
    fn record_hit_increments() {
        let request = RequestPattern {
            method: Some(HttpMethod::Get),
            url: UrlPattern::Any,
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        };

        let mut stub = StubMapping::new(request, ResponseDefinition::default());
        assert_eq!(stub.hit_count, 0);
        assert!(stub.last_hit_at.is_none());

        stub.record_hit();
        assert_eq!(stub.hit_count, 1);
        assert!(stub.last_hit_at.is_some());
    }

    #[test]
    fn serialize_deserialize_roundtrip() {
        let request = RequestPattern {
            method: Some(HttpMethod::Post),
            url: UrlPattern::UrlPath("/api/users".to_string()),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        };

        let response = ResponseDefinition {
            status: 201,
            body: Some(ResponseBody::Json(
                serde_json::json!({"id": 1, "name": "John"}),
            )),
            headers: {
                let mut h = HashMap::new();
                h.insert(
                    "Content-Type".to_string(),
                    vec!["application/json".to_string()],
                );
                h
            },
            ..Default::default()
        };

        let stub = StubMapping::new(request, response);
        let json = serde_json::to_string_pretty(&stub).unwrap();
        let deserialized: StubMapping = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.id, stub.id);
        assert_eq!(deserialized.status(), 201);
    }

    #[test]
    fn response_first_unsupported_flags_unimplemented_features() {
        let ok = ResponseDefinition {
            body: Some(ResponseBody::Literal("hi".into())),
            ..Default::default()
        };
        assert!(ok.first_unsupported().is_none());

        let file_body = ResponseDefinition {
            body: Some(ResponseBody::File("x.json".into())),
            ..Default::default()
        };
        assert_eq!(file_body.first_unsupported(), Some("ResponseBody::File"));

        let lognormal = ResponseDefinition {
            delay: Some(DelaySpec::LogNormal {
                median: 1.0,
                sigma: 0.5,
            }),
            ..Default::default()
        };
        assert_eq!(lognormal.first_unsupported(), Some("DelaySpec::LogNormal"));

        let fault = ResponseDefinition {
            fault: Some(FaultType::EmptyResponse),
            ..Default::default()
        };
        assert_eq!(fault.first_unsupported(), Some("fault (fault injection)"));

        let proxy = ResponseDefinition {
            proxy_base_url: Some("http://example.com".into()),
            ..Default::default()
        };
        assert_eq!(proxy.first_unsupported(), Some("proxy_base_url"));
    }

    #[test]
    fn response_unsupported_features_lists_all_offenders() {
        let ok = ResponseDefinition::default();
        assert!(ok.unsupported_features().is_empty());

        // Multiple unsupported features are all reported, so updates can
        // grandfather exactly the set an existing stub already carries.
        let combined = ResponseDefinition {
            fault: Some(FaultType::EmptyResponse),
            proxy_base_url: Some("http://example.com".into()),
            delay: Some(DelaySpec::LogNormal {
                median: 1.0,
                sigma: 0.5,
            }),
            ..Default::default()
        };
        assert_eq!(
            combined.unsupported_features(),
            vec![
                "fault (fault injection)",
                "proxy_base_url",
                "DelaySpec::LogNormal"
            ]
        );
        assert_eq!(
            combined.first_unsupported(),
            Some("fault (fault injection)")
        );
    }
}
