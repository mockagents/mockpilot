use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::stub::websocket::WebSocketStub;
use std::sync::Arc;
use uuid::Uuid;

use crate::routes::AdminState;

#[derive(serde::Serialize)]
pub struct WebSocketStubListResponse {
    pub stubs: Vec<WebSocketStub>,
    pub total: u64,
}

pub async fn list_websocket_stubs(
    State(state): State<Arc<AdminState>>,
) -> Result<Json<WebSocketStubListResponse>, StatusCode> {
    let stubs = state
        .storage
        .websocket_stubs
        .get_all()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let total = stubs.len() as u64;
    Ok(Json(WebSocketStubListResponse { stubs, total }))
}

pub async fn create_websocket_stub(
    State(state): State<Arc<AdminState>>,
    Json(mut stub): Json<WebSocketStub>,
) -> Result<(StatusCode, Json<WebSocketStub>), StatusCode> {
    if stub.id == Uuid::nil() {
        stub.id = Uuid::new_v4();
    }

    state
        .storage
        .websocket_stubs
        .insert(&stub)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Publish event
    let event = serde_json::json!({
        "type": "websocket_stub_created",
        "data": { "id": stub.id.to_string(), "name": stub.name }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok((StatusCode::CREATED, Json(stub)))
}

pub async fn get_websocket_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<WebSocketStub>, StatusCode> {
    match state.storage.websocket_stubs.get(&id).await {
        Ok(Some(stub)) => Ok(Json(stub)),
        Ok(None) => Err(StatusCode::NOT_FOUND),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

pub async fn update_websocket_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
    Json(mut stub): Json<WebSocketStub>,
) -> Result<Json<WebSocketStub>, StatusCode> {
    // Verify it exists first.
    state
        .storage
        .websocket_stubs
        .get(&id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    stub.id = id;
    state
        .storage
        .websocket_stubs
        .insert(&stub)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let event = serde_json::json!({
        "type": "websocket_stub_updated",
        "data": { "id": id.to_string() }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok(Json(stub))
}

pub async fn delete_websocket_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    let deleted = state
        .storage
        .websocket_stubs
        .delete(&id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if !deleted {
        return Err(StatusCode::NOT_FOUND);
    }

    // Publish event
    let event = serde_json::json!({
        "type": "websocket_stub_deleted",
        "data": { "id": id.to_string() }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockpilot_core::matching::StringPattern;
    use mockpilot_core::stub::websocket::MessageExchange;

    #[test]
    fn test_websocket_stub_list_response_serialization() {
        let stubs = vec![WebSocketStub {
            id: Uuid::new_v4(),
            name: Some("Test WS".to_string()),
            url_pattern: "/ws/test".to_string(),
            priority: 5,
            on_connect: None,
            exchanges: vec![MessageExchange {
                request_pattern: StringPattern::EqualTo("hello".to_string()),
                response: "world".to_string(),
                delay_ms: None,
            }],
        }];
        let response = WebSocketStubListResponse {
            stubs: stubs.clone(),
            total: 1,
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["total"], 1);
        assert_eq!(json["stubs"][0]["urlPattern"], "/ws/test");
    }
}
