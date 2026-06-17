use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::matching::StringPattern;

/// A WebSocket stub definition: matches incoming WS connections by URL and
/// exchanges messages based on pattern-matched request/response pairs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSocketStub {
    pub id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub url_pattern: String,
    /// Selection priority when multiple stubs match the same URL. Lower number =
    /// higher priority (consistent with `StubMapping`). Defaults to 5.
    #[serde(default = "default_ws_priority")]
    pub priority: i32,
    /// Optional message to send immediately after connection is established.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_connect: Option<String>,
    /// Ordered list of message exchanges: each incoming message is tested
    /// against request_pattern; if matched, the corresponding response is sent.
    #[serde(default)]
    pub exchanges: Vec<MessageExchange>,
}

/// A single request-pattern / response pair within a WebSocket stub.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageExchange {
    pub request_pattern: StringPattern,
    pub response: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<u64>,
}

fn default_ws_priority() -> i32 {
    5
}

impl WebSocketStub {
    pub fn new(url_pattern: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: None,
            url_pattern,
            priority: default_ws_priority(),
            on_connect: None,
            exchanges: vec![],
        }
    }

    /// Check whether the given request path matches this stub's URL pattern.
    pub fn matches_url(&self, path: &str) -> bool {
        path == self.url_pattern || path.starts_with(&format!("{}/", self.url_pattern))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_websocket_stub() {
        let stub = WebSocketStub::new("/ws/chat".to_string());
        assert_eq!(stub.url_pattern, "/ws/chat");
        assert!(stub.name.is_none());
        assert!(stub.on_connect.is_none());
        assert!(stub.exchanges.is_empty());
    }

    #[test]
    fn test_matches_url_exact() {
        let stub = WebSocketStub::new("/ws/chat".to_string());
        assert!(stub.matches_url("/ws/chat"));
        assert!(!stub.matches_url("/ws/other"));
    }

    #[test]
    fn test_matches_url_prefix() {
        let stub = WebSocketStub::new("/ws/chat".to_string());
        assert!(stub.matches_url("/ws/chat/room1"));
        assert!(!stub.matches_url("/ws/chatnope"));
    }

    #[test]
    fn test_serialization_roundtrip() {
        let stub = WebSocketStub {
            id: Uuid::new_v4(),
            name: Some("Chat stub".to_string()),
            url_pattern: "/ws/chat".to_string(),
            priority: 5,
            on_connect: Some("Welcome!".to_string()),
            exchanges: vec![MessageExchange {
                request_pattern: StringPattern::EqualTo("ping".to_string()),
                response: "pong".to_string(),
                delay_ms: Some(100),
            }],
        };
        let json = serde_json::to_string(&stub).unwrap();
        let deserialized: WebSocketStub = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.url_pattern, "/ws/chat");
        assert_eq!(deserialized.on_connect, Some("Welcome!".to_string()));
        assert_eq!(deserialized.exchanges.len(), 1);
        assert_eq!(deserialized.exchanges[0].response, "pong");
        assert_eq!(deserialized.exchanges[0].delay_ms, Some(100));
    }
}
