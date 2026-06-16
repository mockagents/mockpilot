use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::stub::grpc::GrpcStub;
use std::sync::Arc;
use uuid::Uuid;

use crate::routes::AdminState;

#[derive(serde::Serialize)]
pub struct GrpcStubListResponse {
    pub stubs: Vec<GrpcStub>,
    pub total: u64,
}

pub async fn list_grpc_stubs(
    State(state): State<Arc<AdminState>>,
) -> Result<Json<GrpcStubListResponse>, StatusCode> {
    let stubs = state
        .storage
        .grpc_stubs
        .get_all()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let total = stubs.len() as u64;
    Ok(Json(GrpcStubListResponse { stubs, total }))
}

pub async fn create_grpc_stub(
    State(state): State<Arc<AdminState>>,
    Json(mut stub): Json<GrpcStub>,
) -> Result<(StatusCode, Json<GrpcStub>), StatusCode> {
    if stub.id == Uuid::nil() {
        stub.id = Uuid::new_v4();
    }

    state
        .storage
        .grpc_stubs
        .insert(&stub)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Publish event
    let event = serde_json::json!({
        "type": "grpc_stub_created",
        "data": {
            "id": stub.id.to_string(),
            "name": stub.name,
            "service": stub.service,
            "method": stub.method,
        }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok((StatusCode::CREATED, Json(stub)))
}

pub async fn get_grpc_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<GrpcStub>, StatusCode> {
    match state.storage.grpc_stubs.get(&id).await {
        Ok(Some(stub)) => Ok(Json(stub)),
        Ok(None) => Err(StatusCode::NOT_FOUND),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

pub async fn update_grpc_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
    Json(mut stub): Json<GrpcStub>,
) -> Result<Json<GrpcStub>, StatusCode> {
    // Verify it exists first.
    state
        .storage
        .grpc_stubs
        .get(&id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    stub.id = id;
    state
        .storage
        .grpc_stubs
        .insert(&stub)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let event = serde_json::json!({
        "type": "grpc_stub_updated",
        "data": { "id": id.to_string() }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok(Json(stub))
}

pub async fn delete_grpc_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    let deleted = state
        .storage
        .grpc_stubs
        .delete(&id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if !deleted {
        return Err(StatusCode::NOT_FOUND);
    }

    // Publish event
    let event = serde_json::json!({
        "type": "grpc_stub_deleted",
        "data": { "id": id.to_string() }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok(StatusCode::NO_CONTENT)
}
