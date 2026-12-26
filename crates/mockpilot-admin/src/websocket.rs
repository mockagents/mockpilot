use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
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
    StubMatched { event: serde_json::Value },
    StubUnmatched { url: String, method: String },
    StubCreated { id: String, name: Option<String> },
    StubUpdated { id: String },
    StubDeleted { id: String },
    RecordingStarted { target_url: String },
    RecordingStopped { stubs_generated: u64 },
}

/// Query parameters for the WebSocket endpoint.
#[derive(serde::Deserialize, Default)]
pub struct WsParams {
    /// Comma-separated list of event types to subscribe to.
    /// If omitted, all events are forwarded.
    #[serde(default)]
    pub events: Option<String>,
    /// Browser readiness/authentication control protocol; never carries a key.
    pub client: Option<String>,
}

/// Axum handler that upgrades HTTP to WebSocket.
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    Query(params): Query<WsParams>,
    State(state): State<Arc<AdminState>>,
) -> axum::response::Response {
    let expected_key = match state.admin_api_key.as_ref() {
        Some(expected) => match crate::routes::provided_api_key(&headers) {
            Some(provided) if provided == expected => None,
            Some(_) => return StatusCode::UNAUTHORIZED.into_response(),
            None => Some(expected.clone()),
        },
        None => None,
    };
    let send_ready = expected_key.is_some() || params.client.as_deref() == Some("browser-v1");
    // Already-authorized clients keep their existing event-only stream and
    // subscription timing. Browser first-frame clients subscribe after auth.
    let authorized_rx = expected_key.is_none().then(|| state.event_tx.subscribe());
    let event_filter: Option<Vec<String>> = params
        .events
        .map(|e| e.split(',').map(|s| s.trim().to_string()).collect());
    ws.max_message_size(16 * 1024)
        .max_frame_size(16 * 1024)
        .on_upgrade(move |socket| {
            handle_ws(
                socket,
                state.event_tx.clone(),
                event_filter,
                expected_key,
                send_ready,
                authorized_rx,
            )
        })
}

const AUTH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Authenticate {
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "apiKey")]
    api_key: String,
}

async fn handle_ws(
    mut socket: WebSocket,
    event_tx: broadcast::Sender<String>,
    event_filter: Option<Vec<String>>,
    expected_key: Option<String>,
    send_ready: bool,
    authorized_rx: Option<broadcast::Receiver<String>>,
) {
    if let Some(expected) = expected_key {
        if socket
            .send(Message::Text(r#"{"type":"auth_required"}"#.into()))
            .await
            .is_err()
        {
            return;
        }
        let authenticated = match tokio::time::timeout(AUTH_TIMEOUT, socket.recv()).await {
            Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<Authenticate>(&text)
                .is_ok_and(|message| message.kind == "authenticate" && message.api_key == expected),
            _ => false,
        };
        if !authenticated {
            let _ = socket
                .send(Message::Close(Some(CloseFrame {
                    code: 4401,
                    reason: "Authentication required".into(),
                })))
                .await;
            return;
        }
    }
    // Subscribe only after authentication; pre-auth events must never be queued
    // for this client. Clients resync REST state after ready or a lag notice.
    let mut rx = authorized_rx.unwrap_or_else(|| event_tx.subscribe());
    if send_ready
        && socket
            .send(Message::Text(r#"{"type":"ready"}"#.into()))
            .await
            .is_err()
    {
        return;
    }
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

#[cfg(test)]
mod auth_tests {
    use super::*;
    use tokio_tungstenite::{
        connect_async,
        tungstenite::{client::IntoClientRequest, Message as ClientMessage},
    };
    type Client = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;
    async fn server(key: Option<&str>) -> (String, Arc<AdminState>, tokio::task::JoinHandle<()>) {
        let state = crate::routes::auth_tests::state(key);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = crate::routes::admin_router(state.clone());
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (format!("ws://{address}/ws"), state, task)
    }
    async fn next(client: &mut Client) -> ClientMessage {
        tokio::time::timeout(std::time::Duration::from_secs(7), client.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
    }
    async fn control(client: &mut Client, expected: &str) {
        let message = next(client).await;
        let value: serde_json::Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
        assert_eq!(value["type"], expected);
    }
    #[tokio::test]
    async fn browser_auth_subscribes_only_after_valid_first_frame() {
        let (url, state, task) = server(Some("test-key")).await;
        let (mut client, _) = connect_async(url).await.unwrap();
        control(&mut client, "auth_required").await;
        assert_eq!(state.event_tx.receiver_count(), 0);
        assert!(state
            .event_tx
            .send(r#"{"type":"private_before_auth"}"#.into())
            .is_err());
        client
            .send(ClientMessage::Text(
                r#"{"type":"authenticate","apiKey":"test-key"}"#.into(),
            ))
            .await
            .unwrap();
        control(&mut client, "ready").await;
        assert_eq!(state.event_tx.receiver_count(), 1);
        state
            .event_tx
            .send(r#"{"type":"stub_created","data":{"id":"abc"}}"#.into())
            .unwrap();
        control(&mut client, "stub_created").await;
        client.close(None).await.unwrap();
        task.abort();
    }
    #[tokio::test]
    async fn wrong_malformed_or_missing_socket_credentials_never_receive_events() {
        let (url, state, task) = server(Some("test-key")).await;
        for auth in [
            Some(r#"{"type":"authenticate","apiKey":"wrong"}"#),
            Some(r#"{"type":"subscribe"}"#),
            None,
        ] {
            let (mut client, _) = connect_async(&url).await.unwrap();
            control(&mut client, "auth_required").await;
            assert_eq!(state.event_tx.receiver_count(), 0);
            if let Some(frame) = auth {
                client
                    .send(ClientMessage::Text(frame.into()))
                    .await
                    .unwrap();
            }
            match next(&mut client).await {
                ClientMessage::Close(Some(frame)) => assert_eq!(u16::from(frame.code), 4401),
                other => panic!("Expected authentication close, received {other:?}"),
            }
        }
        task.abort();
    }
    #[tokio::test]
    async fn header_auth_and_unprotected_sockets_remain_supported() {
        let (url, state, task) = server(Some("test-key")).await;
        for (name, value) in [
            ("x-api-key", "test-key"),
            ("authorization", "Bearer test-key"),
        ] {
            let mut request = url.clone().into_client_request().unwrap();
            request.headers_mut().insert(name, value.parse().unwrap());
            let (mut client, _) = connect_async(request).await.unwrap();
            state
                .event_tx
                .send(r#"{"type":"stub_deleted","data":{"id":"abc"}}"#.into())
                .unwrap();
            control(&mut client, "stub_deleted").await;
            client.close(None).await.unwrap();
        }
        let mut request = url.into_client_request().unwrap();
        request
            .headers_mut()
            .insert("x-api-key", "wrong".parse().unwrap());
        assert!(connect_async(request).await.is_err());
        task.abort();
        let (url, state, task) = server(None).await;
        let (mut client, _) = connect_async(&url).await.unwrap();
        state
            .event_tx
            .send(r#"{"type":"stub_deleted","data":{"id":"abc"}}"#.into())
            .unwrap();
        control(&mut client, "stub_deleted").await;
        client.close(None).await.unwrap();
        let (mut client, _) = connect_async(format!("{url}?client=browser-v1"))
            .await
            .unwrap();
        control(&mut client, "ready").await;
        client.close(None).await.unwrap();
        task.abort();
    }
}
