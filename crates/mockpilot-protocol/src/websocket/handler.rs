use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, Uri};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use mockpilot_core::journal::{RecordedRequest, RecordedResponse, ServeEvent};
use mockpilot_core::matching::MatchResult;
use mockpilot_core::stub::websocket::WebSocketStub;
use mockpilot_storage::traits::Storage;
use std::sync::Arc;
use std::time::Duration;

/// Handler for WebSocket protocol mock connections.
pub struct WebSocketHandler;

impl WebSocketHandler {
    /// Check if a request is a WebSocket upgrade request.
    pub fn is_websocket_upgrade(headers: &HeaderMap) -> bool {
        headers
            .get("upgrade")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.eq_ignore_ascii_case("websocket"))
            .unwrap_or(false)
    }

    /// Try to handle a WebSocket upgrade request. Returns None if no matching stub found.
    pub async fn try_handle(
        ws: WebSocketUpgrade,
        storage: Arc<Storage>,
        uri: &Uri,
    ) -> Option<Response> {
        let _guard = storage.isolation.gate.read().await;
        let mut session = storage.isolation.subscribe();
        let path = uri.path();
        let mut stubs = storage.websocket_stubs.find_by_url(path).await.ok()?;
        // Select by priority (lower = higher) rather than arbitrary insertion
        // order, so a higher-priority stub can override an earlier one (MP-047).
        stubs.sort_by_key(|s| s.priority);
        let stub = stubs.into_iter().next()?;

        tracing::info!(
            "WebSocket stub matched: id={}, url={}",
            stub.id,
            stub.url_pattern
        );

        let storage_clone = storage.clone();
        let path_owned = path.to_string();

        Some(
            ws.on_upgrade(move |socket| async move {
                let journal_session = session.clone();
                // Cancel idle or delayed old-generation connections on reset.
                tokio::select! {
                    biased;
                    _ = session.changed() => {},
                    _ = handle_websocket(socket, stub, storage_clone, path_owned, journal_session) => {},
                }
            })
                .into_response(),
        )
    }
}

/// Handle an upgraded WebSocket connection using the matched stub.
async fn handle_websocket(
    socket: WebSocket,
    stub: WebSocketStub,
    storage: Arc<Storage>,
    path: String,
    session: tokio::sync::watch::Receiver<u64>,
) {
    let (mut sender, mut receiver) = socket.split();

    // Send on_connect message if defined
    if let Some(ref msg) = stub.on_connect {
        tracing::debug!("Sending on_connect message for stub {}", stub.id);
        if sender
            .send(Message::Text(msg.clone().into()))
            .await
            .is_err()
        {
            tracing::warn!("Failed to send on_connect message");
            return;
        }

        // Record the on_connect as a journal event
        let event = ServeEvent::matched(
            stub.id,
            RecordedRequest {
                url: path.clone(),
                method: "WEBSOCKET".to_string(),
                headers: Default::default(),
                body: Some("<<connected>>".to_string()),
                query_params: Default::default(),
            },
            RecordedResponse {
                status: 101,
                headers: Default::default(),
                body: Some(msg.clone()),
            },
            MatchResult::exact(),
            0,
        );
        record_session_event(&storage, &session, &event).await;
    }

    // Process incoming messages
    while let Some(msg) = receiver.next().await {
        let msg = match msg {
            Ok(Message::Text(text)) => text.to_string(),
            Ok(Message::Binary(data)) => String::from_utf8_lossy(&data).to_string(),
            Ok(Message::Close(_)) => {
                tracing::debug!("WebSocket closed by client for stub {}", stub.id);
                break;
            }
            Ok(Message::Ping(data)) => {
                let _ = sender.send(Message::Pong(data)).await;
                continue;
            }
            Ok(_) => continue,
            Err(e) => {
                tracing::debug!("WebSocket error for stub {}: {}", stub.id, e);
                break;
            }
        };

        tracing::debug!("WebSocket received message for stub {}: {}", stub.id, &msg);

        // Match against exchanges
        let mut matched = false;
        for exchange in &stub.exchanges {
            let result = exchange.request_pattern.matches(Some(&msg));
            if result.is_exact {
                matched = true;

                // Apply delay if specified
                if let Some(delay_ms) = exchange.delay_ms {
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }

                // Send response
                if sender
                    .send(Message::Text(exchange.response.clone().into()))
                    .await
                    .is_err()
                {
                    tracing::warn!("Failed to send WebSocket response");
                    return;
                }

                // Record the exchange in journal
                let event = ServeEvent::matched(
                    stub.id,
                    RecordedRequest {
                        url: path.clone(),
                        method: "WEBSOCKET".to_string(),
                        headers: Default::default(),
                        body: Some(msg.clone()),
                        query_params: Default::default(),
                    },
                    RecordedResponse {
                        status: 200,
                        headers: Default::default(),
                        body: Some(exchange.response.clone()),
                    },
                    MatchResult::exact(),
                    0,
                );
                record_session_event(&storage, &session, &event).await;

                break;
            }
        }

        if !matched {
            tracing::debug!(
                "No matching exchange for message on stub {}: {}",
                stub.id,
                &msg
            );

            // Record unmatched message in journal
            let event = ServeEvent::unmatched(
                RecordedRequest {
                    url: path.clone(),
                    method: "WEBSOCKET".to_string(),
                    headers: Default::default(),
                    body: Some(msg),
                    query_params: Default::default(),
                },
                MatchResult::no_match("No matching WebSocket exchange"),
            );
            record_session_event(&storage, &session, &event).await;
        }
    }
}

/// The reset signal can race a message that has already begun sending.
/// Check under the admission gate before writing any old-generation event.
async fn record_session_event(
    storage: &Storage,
    session: &tokio::sync::watch::Receiver<u64>,
    event: &ServeEvent,
) {
    let _guard = storage.isolation.gate.read().await;
    if !session.has_changed().unwrap_or(true) {
        let _ = storage.journal.add(event).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;
    use mockpilot_core::matching::StringPattern;
    use mockpilot_core::stub::websocket::{MessageExchange, WebSocketStub};

    #[test]
    fn test_is_websocket_upgrade() {
        let mut headers = HeaderMap::new();
        assert!(!WebSocketHandler::is_websocket_upgrade(&headers));

        headers.insert("upgrade", HeaderValue::from_static("websocket"));
        assert!(WebSocketHandler::is_websocket_upgrade(&headers));

        headers.insert("upgrade", HeaderValue::from_static("WebSocket"));
        assert!(WebSocketHandler::is_websocket_upgrade(&headers));

        headers.insert("upgrade", HeaderValue::from_static("h2c"));
        assert!(!WebSocketHandler::is_websocket_upgrade(&headers));
    }

    #[tokio::test]
    async fn test_try_handle_no_matching_stub() {
        let storage = Arc::new(mockpilot_storage::memory::create_memory_storage());
        let _uri: Uri = "/ws/chat".parse().unwrap();

        // We can't easily create a WebSocketUpgrade in tests, so we test
        // the stub lookup path by checking find_by_url directly
        let stubs = storage
            .websocket_stubs
            .find_by_url("/ws/chat")
            .await
            .unwrap();
        assert!(stubs.is_empty());
    }

    #[tokio::test]
    async fn test_stub_lookup_with_matching_stub() {
        let storage = Arc::new(mockpilot_storage::memory::create_memory_storage());

        let stub = WebSocketStub {
            id: uuid::Uuid::new_v4(),
            name: Some("Chat WS".to_string()),
            url_pattern: "/ws/chat".to_string(),
            priority: 5,
            on_connect: Some("Welcome to chat!".to_string()),
            exchanges: vec![MessageExchange {
                request_pattern: StringPattern::EqualTo("ping".to_string()),
                response: "pong".to_string(),
                delay_ms: None,
            }],
        };
        storage.websocket_stubs.insert(&stub).await.unwrap();

        let stubs = storage
            .websocket_stubs
            .find_by_url("/ws/chat")
            .await
            .unwrap();
        assert_eq!(stubs.len(), 1);
        assert_eq!(stubs[0].url_pattern, "/ws/chat");
        assert_eq!(stubs[0].on_connect, Some("Welcome to chat!".to_string()));
    }

    #[tokio::test]
    async fn test_exchange_pattern_matching() {
        let exchange = MessageExchange {
            request_pattern: StringPattern::Contains("hello".to_string()),
            response: "Hi there!".to_string(),
            delay_ms: None,
        };

        let result = exchange.request_pattern.matches(Some("hello world"));
        assert!(result.is_exact);

        let result = exchange.request_pattern.matches(Some("goodbye"));
        assert!(!result.is_exact);
    }

    #[tokio::test]
    async fn test_exchange_regex_matching() {
        let exchange = MessageExchange {
            request_pattern: StringPattern::Matches(r"^\d+$".to_string()),
            response: "Got a number!".to_string(),
            delay_ms: Some(50),
        };

        let result = exchange.request_pattern.matches(Some("12345"));
        assert!(result.is_exact);

        let result = exchange.request_pattern.matches(Some("abc"));
        assert!(!result.is_exact);
    }
}
