use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::stub::graphql::GraphqlStub;
use std::sync::Arc;
use uuid::Uuid;

use crate::routes::AdminState;

#[derive(serde::Serialize)]
pub struct GraphqlStubListResponse {
    pub stubs: Vec<GraphqlStub>,
    pub total: u64,
}

pub async fn list_graphql_stubs(
    State(state): State<Arc<AdminState>>,
) -> Result<Json<GraphqlStubListResponse>, StatusCode> {
    let stubs = state
        .storage
        .graphql_stubs
        .get_all()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let total = stubs.len() as u64;
    Ok(Json(GraphqlStubListResponse { stubs, total }))
}

pub async fn create_graphql_stub(
    State(state): State<Arc<AdminState>>,
    Json(mut stub): Json<GraphqlStub>,
) -> Result<(StatusCode, Json<GraphqlStub>), StatusCode> {
    if stub.id == Uuid::nil() {
        stub.id = Uuid::new_v4();
    }

    state
        .storage
        .graphql_stubs
        .insert(&stub)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Publish event
    let event = serde_json::json!({
        "type": "graphql_stub_created",
        "data": { "id": stub.id.to_string(), "name": stub.name }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok((StatusCode::CREATED, Json(stub)))
}

pub async fn delete_graphql_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    let deleted = state
        .storage
        .graphql_stubs
        .delete(&id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if !deleted {
        return Err(StatusCode::NOT_FOUND);
    }

    // Publish event
    let event = serde_json::json!({
        "type": "graphql_stub_deleted",
        "data": { "id": id.to_string() }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok(StatusCode::NO_CONTENT)
}
