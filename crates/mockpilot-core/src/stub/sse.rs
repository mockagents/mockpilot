use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Defines an SSE (Server-Sent Events) stub that streams events to clients.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SseStub {
    pub id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub url_pattern: String,
    pub events: Vec<SseEvent>,
    #[serde(default)]
    pub repeat: bool,
}

/// A single event within an SSE stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SseEvent {
    /// SSE event type (the `event:` field). If None, no event type line is sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_type: Option<String>,
    /// The data payload (the `data:` field).
    pub data: String,
    /// Optional event ID (the `id:` field).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Delay in milliseconds before sending this event.
    #[serde(default = "default_delay")]
    pub delay_ms: u64,
}

fn default_delay() -> u64 {
    1000
}

impl SseStub {
    pub fn new(url_pattern: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: None,
            url_pattern,
            events: vec![],
            repeat: false,
        }
    }

    /// Check if this stub matches the given URL path (exact match).
    pub fn matches_url(&self, path: &str) -> bool {
        path == self.url_pattern
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sse_stub_new() {
        let stub = SseStub::new("/events".to_string());
        assert_eq!(stub.url_pattern, "/events");
        assert!(stub.events.is_empty());
        assert!(!stub.repeat);
        assert!(stub.name.is_none());
    }

    #[test]
    fn test_sse_stub_matches_url() {
        let stub = SseStub::new("/api/events".to_string());
        assert!(stub.matches_url("/api/events"));
        assert!(!stub.matches_url("/api/other"));
        assert!(!stub.matches_url("/api/events/sub"));
    }

    #[test]
    fn test_sse_event_default_delay() {
        let json = r#"{"data":"hello"}"#;
        let event: SseEvent = serde_json::from_str(json).unwrap();
        assert_eq!(event.delay_ms, 1000);
        assert!(event.event_type.is_none());
        assert!(event.id.is_none());
    }

    #[test]
    fn test_sse_stub_serialization_roundtrip() {
        let stub = SseStub {
            id: Uuid::new_v4(),
            name: Some("test-stream".to_string()),
            url_pattern: "/stream".to_string(),
            events: vec![
                SseEvent {
                    event_type: Some("message".to_string()),
                    data: r#"{"count":1}"#.to_string(),
                    id: Some("1".to_string()),
                    delay_ms: 500,
                },
                SseEvent {
                    event_type: None,
                    data: "plain text".to_string(),
                    id: None,
                    delay_ms: 1000,
                },
            ],
            repeat: true,
        };

        let json = serde_json::to_string(&stub).unwrap();
        let deserialized: SseStub = serde_json::from_str(&json).unwrap();

        assert_eq!(deserialized.id, stub.id);
        assert_eq!(deserialized.name, stub.name);
        assert_eq!(deserialized.url_pattern, stub.url_pattern);
        assert_eq!(deserialized.events.len(), 2);
        assert_eq!(
            deserialized.events[0].event_type,
            Some("message".to_string())
        );
        assert_eq!(deserialized.events[0].delay_ms, 500);
        assert_eq!(deserialized.events[1].data, "plain text");
        assert!(deserialized.repeat);
    }

    #[test]
    fn test_sse_stub_camel_case_serialization() {
        let stub = SseStub {
            id: Uuid::nil(),
            name: None,
            url_pattern: "/test".to_string(),
            events: vec![SseEvent {
                event_type: Some("ping".to_string()),
                data: "pong".to_string(),
                id: None,
                delay_ms: 100,
            }],
            repeat: false,
        };

        let json = serde_json::to_string(&stub).unwrap();
        assert!(json.contains("urlPattern"));
        assert!(json.contains("eventType"));
        assert!(json.contains("delayMs"));
    }

    #[test]
    fn test_sse_stub_skip_serializing_none() {
        let stub = SseStub {
            id: Uuid::nil(),
            name: None,
            url_pattern: "/test".to_string(),
            events: vec![],
            repeat: false,
        };

        let json = serde_json::to_string(&stub).unwrap();
        // name should be omitted when None
        assert!(!json.contains("name"));
    }
}
