use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use tokio::sync::broadcast;

use crate::routes::AdminState;

/// Event types emitted by MockPilot over the WebSocket event bus.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "data")]
#[serde(rename_all = "snake_case")]
pub enum MockPilotEvent {
    StubMatched {
        event: serde_json::Value,
    },
    StubUnmatched {
        url: String,
        method: String,
    },
    StubCreated {
        id: String,
        name: Option<String>,
    },
    StubUpdated {
        id: String,
    },
    StubDeleted {
        id: String,
    },
    RecordingStarted {
        target_url: String,
    },
    RecordingStopped {
        stubs_generated: u64,
    },
}

/// Query parameters for the WebSocket endpoint.
#[derive(serde::Deserialize, Default)]
pub struct WsParams {
    /// Comma-separated list of event types to subscribe to.
    /// If omitted, all events are forwarded.
    #[serde(default)]
    pub events: Option<String>,
}

/// Axum handler that upgrades HTTP to WebSocket.
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(params): Query<WsParams>,
    State(state): State<Arc<AdminState>>,
) -> impl IntoResponse {
    let rx = state.event_tx.subscribe();
    let event_filter: Option<Vec<String>> = params.events.map(|e| {
        e.split(',').map(|s| s.trim().to_string()).collect()
    });
    ws.on_upgrade(move |socket| handle_ws(socket, rx, event_filter))
}

async fn handle_ws(
    socket: WebSocket,
    mut rx: broadcast::Receiver<String>,
    event_filter: Option<Vec<String>>,
) {
    let (mut sender, mut receiver) = socket.split();

    loop {
        tokio::select! {
            msg = rx.recv() => {
                match msg {
                    Ok(event_json) => {
                        // Apply filter if set
                        if let Some(ref filter) = event_filter {
                            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&event_json) {
                                if let Some(event_type) = parsed.get("type").and_then(|t| t.as_str()) {
                                    if !filter.iter().any(|f| f == event_type) {
                                        continue;
                                    }
                                }
                            }
                        }
                        if sender.send(Message::Text(event_json.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(missed)) => {
                        // The channel capacity (256, see start_admin_server) was
                        // exceeded and this client missed `missed` events. Tell
                        // it so the UI can resync instead of showing stale state.
                        let notice = format!(r#"{{"type":"lagged","missed":{}}}"#, missed);
                        if sender.send(Message::Text(notice.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            msg = receiver.next() => {
                match msg {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(Message::Ping(data))) => {
                        if sender.send(Message::Pong(data)).await.is_err() {
                            break;
                        }
                    }
                    _ => {} // Ignore other messages
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_event_serialization() {
        let event = MockPilotEvent::StubCreated {
            id: "abc-123".to_string(),
            name: Some("My Stub".to_string()),
        };
        let json = serde_json::to_string(&event).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["type"], "stub_created");
        assert_eq!(parsed["data"]["id"], "abc-123");
        assert_eq!(parsed["data"]["name"], "My Stub");
    }

    #[test]
    fn test_event_deserialization() {
        let json = r#"{"type":"stub_deleted","data":{"id":"xyz-456"}}"#;
        let event: MockPilotEvent = serde_json::from_str(json).unwrap();
        match event {
            MockPilotEvent::StubDeleted { id } => assert_eq!(id, "xyz-456"),
            _ => panic!("Expected StubDeleted"),
        }
    }

    #[test]
    fn test_stub_unmatched_serialization() {
        let event = MockPilotEvent::StubUnmatched {
            url: "/api/test".to_string(),
            method: "GET".to_string(),
        };
        let json = serde_json::to_string(&event).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["type"], "stub_unmatched");
        assert_eq!(parsed["data"]["url"], "/api/test");
        assert_eq!(parsed["data"]["method"], "GET");
    }

    #[test]
    fn test_recording_started_serialization() {
        let event = MockPilotEvent::RecordingStarted {
            target_url: "https://api.example.com".to_string(),
        };
        let json = serde_json::to_string(&event).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["type"], "recording_started");
        assert_eq!(parsed["data"]["target_url"], "https://api.example.com");
    }

    #[test]
    fn test_recording_stopped_serialization() {
        let event = MockPilotEvent::RecordingStopped {
            stubs_generated: 42,
        };
        let json = serde_json::to_string(&event).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["type"], "recording_stopped");
        assert_eq!(parsed["data"]["stubs_generated"], 42);
    }

    #[test]
    fn test_stub_matched_serialization() {
        let event = MockPilotEvent::StubMatched {
            event: serde_json::json!({"stub_id": "abc", "url": "/test"}),
        };
        let json = serde_json::to_string(&event).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["type"], "stub_matched");
        assert_eq!(parsed["data"]["event"]["stub_id"], "abc");
    }

    #[test]
    fn test_ws_params_default() {
        let params = WsParams::default();
        assert!(params.events.is_none());
    }
}
