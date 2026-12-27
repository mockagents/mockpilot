use axum::http::{HeaderMap, Uri};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::IntoResponse;
use futures_util::stream::{Stream, StreamExt};
use mockpilot_core::stub::sse::SseStub;
use mockpilot_storage::traits::Storage;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

/// Shared state for the SSE handler (stored in the mock server's AppState).
pub struct SseHandler;

impl SseHandler {
    /// Check if a request is an SSE request based on Accept header.
    pub fn is_sse_request(headers: &HeaderMap) -> bool {
        headers
            .get("accept")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.contains("text/event-stream"))
            .unwrap_or(false)
    }

    /// Try to handle a request as SSE. Returns None if no matching SSE stub found.
    pub async fn try_handle(
        storage: &Arc<Storage>,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Option<axum::response::Response> {
        // Only handle SSE requests
        if !Self::is_sse_request(headers) {
            return None;
        }

        let path = uri.path();
        let stubs = storage.sse_stubs.find_by_url(path).await.ok()?;
        let stub = stubs.into_iter().next()?;

        tracing::info!("SSE stub matched: id={}, url={}", stub.id, stub.url_pattern);

        // The HTTP handler holds the admission gate during this lookup.
        // Stop existing streams on successful reset instead of keeping
        // an obsolete repeating stub alive indefinitely.
        let mut session = storage.isolation.subscribe();
        let stream = create_sse_stream(stub).take_until(async move {
            // Dropping the last Storage owner is not a reset notification
            // (standalone handler callers may stream after dropping storage).
            if session.changed().await.is_err() {
                std::future::pending::<()>().await;
            }
        });
        let sse = Sse::new(stream).keep_alive(KeepAlive::default());
        Some(sse.into_response())
    }
}

/// Create an SSE stream from a stub definition.
fn create_sse_stream(stub: SseStub) -> impl Stream<Item = Result<Event, Infallible>> {
    futures_util::stream::unfold(SseStreamState::new(stub), |mut state| async move {
        // Defensive guard for legacy/persisted empty repeating stubs. There is
        // no event to repeat, so end the body instead of indexing events[0].
        if state.stub.events.is_empty() {
            return None;
        }
        // Check if we have more events to send
        if state.index >= state.stub.events.len() {
            if state.stub.repeat {
                state.index = 0;
            } else {
                return None;
            }
        }

        let sse_event = &state.stub.events[state.index];

        // Apply delay before sending
        if sse_event.delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(sse_event.delay_ms)).await;
        } else {
            // An always-ready repeating stream can monopolize the executor.
            // Yield so other requests and cancellation can make progress, even
            // when the consumer reads faster than network backpressure applies.
            tokio::task::yield_now().await;
        }

        // Build the SSE Event
        let mut event = Event::default().data(&sse_event.data);

        if let Some(ref event_type) = sse_event.event_type {
            event = event.event(event_type);
        }

        if let Some(ref id) = sse_event.id {
            event = event.id(id);
        }

        state.index += 1;

        Some((Ok(event), state))
    })
}

/// Internal state for the SSE stream unfold.
struct SseStreamState {
    stub: SseStub,
    index: usize,
}

impl SseStreamState {
    fn new(stub: SseStub) -> Self {
        Self { stub, index: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;
    use mockpilot_core::stub::sse::SseEvent;

    #[test]
    fn test_is_sse_request() {
        let mut headers = HeaderMap::new();
        assert!(!SseHandler::is_sse_request(&headers));

        headers.insert("accept", HeaderValue::from_static("application/json"));
        assert!(!SseHandler::is_sse_request(&headers));

        headers.insert("accept", HeaderValue::from_static("text/event-stream"));
        assert!(SseHandler::is_sse_request(&headers));

        // Also works when text/event-stream is part of a larger accept header
        headers.insert(
            "accept",
            HeaderValue::from_static("text/event-stream, application/json"),
        );
        assert!(SseHandler::is_sse_request(&headers));
    }

    #[tokio::test]
    async fn test_sse_stream_non_repeat() {
        use futures_util::StreamExt;

        let stub = SseStub {
            id: uuid::Uuid::new_v4(),
            name: Some("test".to_string()),
            url_pattern: "/events".to_string(),
            events: vec![
                SseEvent {
                    event_type: Some("message".to_string()),
                    data: "hello".to_string(),
                    id: Some("1".to_string()),
                    delay_ms: 0,
                },
                SseEvent {
                    event_type: None,
                    data: "world".to_string(),
                    id: None,
                    delay_ms: 0,
                },
            ],
            repeat: false,
        };

        let stream = create_sse_stream(stub);
        let events: Vec<_> = stream.collect().await;

        assert_eq!(events.len(), 2);
        assert!(events[0].is_ok());
        assert!(events[1].is_ok());
    }

    #[tokio::test]
    async fn test_sse_stream_empty_events() {
        use futures_util::StreamExt;

        let stub = SseStub {
            id: uuid::Uuid::new_v4(),
            name: None,
            url_pattern: "/empty".to_string(),
            events: vec![],
            repeat: false,
        };

        let stream = create_sse_stream(stub);
        let events: Vec<_> = stream.collect().await;

        assert_eq!(events.len(), 0);
    }

    #[tokio::test]
    async fn test_sse_stream_repeat_mode() {
        use futures_util::StreamExt;

        let stub = SseStub {
            id: uuid::Uuid::new_v4(),
            name: None,
            url_pattern: "/repeat".to_string(),
            events: vec![SseEvent {
                event_type: Some("ping".to_string()),
                data: "pong".to_string(),
                id: None,
                delay_ms: 0,
            }],
            repeat: true,
        };

        let stream = create_sse_stream(stub);
        // Take only 5 events from the infinite stream
        let events: Vec<_> = stream.take(5).collect().await;

        assert_eq!(events.len(), 5);
        for event in &events {
            assert!(event.is_ok());
        }
    }

    #[tokio::test]
    async fn test_try_handle_no_accept_header() {
        let storage = Arc::new(mockpilot_storage::memory::create_memory_storage());
        let uri: Uri = "/events".parse().unwrap();
        let headers = HeaderMap::new();

        let result = SseHandler::try_handle(&storage, &uri, &headers).await;
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn test_try_handle_no_matching_stub() {
        let storage = Arc::new(mockpilot_storage::memory::create_memory_storage());
        let uri: Uri = "/events".parse().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("accept", HeaderValue::from_static("text/event-stream"));

        let result = SseHandler::try_handle(&storage, &uri, &headers).await;
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn test_try_handle_with_matching_stub() {
        let storage = Arc::new(mockpilot_storage::memory::create_memory_storage());

        // Insert an SSE stub
        let stub = SseStub {
            id: uuid::Uuid::new_v4(),
            name: Some("test-sse".to_string()),
            url_pattern: "/api/events".to_string(),
            events: vec![SseEvent {
                event_type: Some("message".to_string()),
                data: "hello".to_string(),
                id: Some("1".to_string()),
                delay_ms: 0,
            }],
            repeat: false,
        };
        storage.sse_stubs.insert(&stub).await.unwrap();

        let uri: Uri = "/api/events".parse().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("accept", HeaderValue::from_static("text/event-stream"));

        let result = SseHandler::try_handle(&storage, &uri, &headers).await;
        assert!(result.is_some());
    }

    async fn response_for_stub(stub: SseStub) -> axum::response::Response {
        let storage = Arc::new(mockpilot_storage::memory::create_memory_storage());
        let uri = stub.url_pattern.parse().unwrap();
        storage.sse_stubs.insert(&stub).await.unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("accept", HeaderValue::from_static("text/event-stream"));
        SseHandler::try_handle(&storage, &uri, &headers)
            .await
            .expect("stored SSE stub should match")
    }

    #[tokio::test]
    async fn empty_stored_streams_end_without_panicking() {
        // Bypass admin validation to cover definitions saved by older versions.
        for repeat in [false, true] {
            let mut stub = SseStub::new("/empty".into());
            stub.repeat = repeat;
            let response = response_for_stub(stub).await;
            assert_eq!(response.status(), axum::http::StatusCode::OK);
            let body = tokio::time::timeout(
                Duration::from_secs(1),
                axum::body::to_bytes(response.into_body(), 1024),
            )
            .await
            .expect("empty SSE stream should finish")
            .unwrap();
            assert!(body.is_empty());
        }
    }

    #[tokio::test]
    async fn finite_handler_body_preserves_wire_events_and_closes() {
        let mut stub = SseStub::new("/finite".into());
        stub.events = vec![
            SseEvent {
                event_type: Some("update".into()),
                data: "first\nsecond".into(),
                id: Some("1".into()),
                delay_ms: 0,
            },
            SseEvent {
                event_type: None,
                data: "last".into(),
                id: None,
                delay_ms: 0,
            },
        ];
        let response = response_for_stub(stub).await;
        assert_eq!(response.headers()["content-type"], "text/event-stream");
        let body = tokio::time::timeout(
            Duration::from_secs(1),
            axum::body::to_bytes(response.into_body(), 4096),
        )
        .await
        .expect("non-repeating body should finish")
        .unwrap();
        let text = std::str::from_utf8(&body).unwrap();
        let frames: Vec<_> = text.split("\n\n").filter(|s| !s.is_empty()).collect();
        assert_eq!(frames.len(), 2);
        assert!(frames[0].contains("event: update\n"));
        assert!(frames[0].contains("id: 1"));
        assert!(frames[0].contains("data: first\ndata: second"));
        assert_eq!(frames[1], "data: last");
    }

    #[tokio::test]
    async fn zero_delay_repeat_allows_other_work_to_progress() {
        use futures_util::StreamExt;
        use std::sync::atomic::{AtomicBool, Ordering};

        let mut stub = SseStub::new("/repeat-fairly".into());
        stub.repeat = true;
        stub.events.push(SseEvent {
            event_type: None,
            data: "tick".into(),
            id: None,
            delay_ms: 0,
        });
        let response = response_for_stub(stub).await;
        let progressed = AtomicBool::new(false);
        let reader = async {
            let mut stream = response.into_body().into_data_stream();
            // Bounded so the regression fails rather than hanging the runtime
            // if a future change removes cooperative scheduling.
            for _ in 0..1000 {
                stream.next().await.expect("repeating body ended").unwrap();
                if progressed.load(Ordering::SeqCst) {
                    return true;
                }
            }
            false
        };
        let other_work = async {
            tokio::task::yield_now().await;
            progressed.store(true, Ordering::SeqCst);
        };
        let (was_fair, ()) = tokio::join!(reader, other_work);
        assert!(was_fair, "a hot SSE stream starved other work");
    }

    #[tokio::test]
    async fn streaming_body_can_be_cancelled_during_a_delay() {
        use futures_util::StreamExt;
        let mut stub = SseStub::new("/cancel".into());
        stub.repeat = true;
        stub.events = vec![
            SseEvent {
                event_type: None,
                data: "ready".into(),
                id: None,
                delay_ms: 0,
            },
            SseEvent {
                event_type: None,
                data: "later".into(),
                id: None,
                delay_ms: 60_000,
            },
        ];
        let response = response_for_stub(stub).await;
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let reader = tokio::spawn(async move {
            let mut stream = response.into_body().into_data_stream();
            stream.next().await.unwrap().unwrap();
            ready_tx.send(()).unwrap();
            while let Some(chunk) = stream.next().await {
                chunk.unwrap();
            }
        });
        tokio::time::timeout(Duration::from_secs(1), ready_rx)
            .await
            .unwrap()
            .unwrap();
        reader.abort();
        let outcome = tokio::time::timeout(Duration::from_secs(1), reader)
            .await
            .expect("stream cancellation must not wait for its delay");
        assert!(outcome.unwrap_err().is_cancelled());
    }
}
