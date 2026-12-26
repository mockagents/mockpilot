use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::stub::sse::SseStub;
use std::sync::Arc;
use uuid::Uuid;

use crate::error::ApiError;
use crate::routes::AdminState;

#[derive(serde::Serialize)]
pub struct SseStubListResponse {
    pub stubs: Vec<SseStub>,
    pub total: u64,
}

pub async fn list_sse_stubs(
    State(state): State<Arc<AdminState>>,
) -> Result<Json<SseStubListResponse>, StatusCode> {
    let stubs = state
        .storage
        .sse_stubs
        .get_all()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let total = stubs.len() as u64;
    Ok(Json(SseStubListResponse { stubs, total }))
}

pub async fn create_sse_stub(
    State(state): State<Arc<AdminState>>,
    Json(mut stub): Json<SseStub>,
) -> Result<(StatusCode, Json<SseStub>), ApiError> {
    if stub.repeat && stub.events.is_empty() {
        return Err(ApiError::unprocessable(
            "events must contain at least one event when repeat is true",
        ));
    }
    if stub.id == Uuid::nil() {
        stub.id = Uuid::new_v4();
    }

    state
        .storage
        .sse_stubs
        .insert(&stub)
        .await
        .map_err(|_| ApiError::internal())?;

    // Publish event
    let event = serde_json::json!({
        "type": "sse_stub_created",
        "data": { "id": stub.id.to_string(), "name": stub.name, "url_pattern": stub.url_pattern }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok((StatusCode::CREATED, Json(stub)))
}

pub async fn get_sse_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<SseStub>, StatusCode> {
    match state.storage.sse_stubs.get(&id).await {
        Ok(Some(stub)) => Ok(Json(stub)),
        Ok(None) => Err(StatusCode::NOT_FOUND),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

pub async fn delete_sse_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    let deleted = state
        .storage
        .sse_stubs
        .delete(&id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if !deleted {
        return Err(StatusCode::NOT_FOUND);
    }

    // Publish event
    let event = serde_json::json!({
        "type": "sse_stub_deleted",
        "data": { "id": id.to_string() }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockpilot_core::stub::sse::SseEvent;

    #[test]
    fn test_sse_stub_list_response_serialization() {
        let stub = SseStub {
            id: Uuid::new_v4(),
            name: Some("test".to_string()),
            url_pattern: "/events".to_string(),
            events: vec![SseEvent {
                event_type: Some("message".to_string()),
                data: "hello".to_string(),
                id: None,
                delay_ms: 1000,
            }],
            repeat: false,
        };

        let response = SseStubListResponse {
            stubs: vec![stub],
            total: 1,
        };

        let json = serde_json::to_string(&response).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed["total"], 1);
        assert_eq!(parsed["stubs"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["stubs"][0]["urlPattern"], "/events");
    }

    #[tokio::test]
    async fn create_route_rejects_empty_repeat_before_storage_or_event_publication() {
        use axum::body::{to_bytes, Body};
        use axum::http::Request;
        use mockpilot_core::matching::StubRouter;
        use mockpilot_core::recording::{RecordingProcessor, RecordingState};
        use tokio::sync::{broadcast, RwLock};
        use tower::ServiceExt;

        let storage = Arc::new(mockpilot_storage::memory::create_memory_storage());
        let (event_tx, mut events) = broadcast::channel(16);
        let state = Arc::new(AdminState {
            storage: storage.clone(),
            router: Arc::new(RwLock::new(StubRouter::new())),
            recording_state: Arc::new(RwLock::new(RecordingState::stopped())),
            recording_processor: Arc::new(RwLock::new(RecordingProcessor::new(vec![], true))),
            event_tx,
            plugin_registry: Arc::new(RwLock::new(mockpilot_plugin::PluginRegistry::new(
                "plugins",
            ))),
            admin_api_key: None,
            admin_allowed_origins: vec![],
        });
        let app = crate::routes::admin_router(state);
        let mut stub = SseStub::new("/events".into());
        stub.repeat = true;
        let request = |stub: &SseStub| {
            Request::builder()
                .method("POST")
                .uri("/sse/stubs")
                .header("Content-Type", "application/json")
                .body(Body::from(serde_json::to_vec(stub).unwrap()))
                .unwrap()
        };
        let response = app.clone().oneshot(request(&stub)).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let error: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert!(error["error"]
            .as_str()
            .unwrap()
            .contains("at least one event"));
        assert!(storage.sse_stubs.get_all().await.unwrap().is_empty());
        assert!(matches!(
            events.try_recv(),
            Err(broadcast::error::TryRecvError::Empty)
        ));

        // Empty finite streams remain valid; repeating streams require an event.
        stub.repeat = false;
        let response = app.clone().oneshot(request(&stub)).await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        assert!(storage.sse_stubs.get(&stub.id).await.unwrap().is_some());
        stub.id = Uuid::new_v4();
        stub.repeat = true;
        stub.events.push(SseEvent {
            event_type: None,
            data: "tick".into(),
            id: None,
            delay_ms: 0,
        });
        let response = app.oneshot(request(&stub)).await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        assert_eq!(storage.sse_stubs.get_all().await.unwrap().len(), 2);
    }
}
