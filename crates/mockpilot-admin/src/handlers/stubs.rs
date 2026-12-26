use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::matching::StubRouter;
use mockpilot_core::stub::StubMapping;
use std::sync::Arc;
use uuid::Uuid;

use crate::error::ApiError;
use crate::routes::AdminState;

#[derive(serde::Serialize)]
pub struct StubListResponse {
    pub stubs: Vec<StubMapping>,
    pub total: u64,
}

pub async fn list_stubs(
    State(state): State<Arc<AdminState>>,
) -> Result<Json<StubListResponse>, StatusCode> {
    let stubs = state
        .storage
        .stubs
        .get_all()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let total = stubs.len() as u64;
    Ok(Json(StubListResponse { stubs, total }))
}

pub async fn get_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<StubMapping>, StatusCode> {
    match state.storage.stubs.get(&id).await {
        Ok(Some(stub)) => Ok(Json(stub)),
        Ok(None) => Err(StatusCode::NOT_FOUND),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

pub async fn create_stub(
    State(state): State<Arc<AdminState>>,
    Json(mut stub): Json<StubMapping>,
) -> Result<(StatusCode, Json<StubMapping>), ApiError> {
    // Reject patterns/response features that aren't implemented yet — they'd
    // never match (or silently no-op) at runtime, so fail fast at creation.
    if let Some(unsupported) = stub.request.first_unsupported_pattern() {
        tracing::warn!(
            "Rejected stub with unimplemented pattern type: {}",
            unsupported
        );
        return Err(ApiError::unprocessable(format!(
            "request pattern uses {unsupported}, which is not implemented yet"
        )));
    }
    if let Some(unsupported) = stub.response.first_unsupported() {
        tracing::warn!(
            "Rejected stub with unimplemented response feature: {}",
            unsupported
        );
        return Err(ApiError::unprocessable(format!(
            "response uses {unsupported}, which is not implemented yet"
        )));
    }

    // Ensure new ID and timestamps
    if stub.id == Uuid::nil() {
        stub.id = Uuid::new_v4();
    }
    let now = chrono::Utc::now();
    stub.created_at = now;
    stub.updated_at = now;

    state
        .storage
        .stubs
        .insert(&stub)
        .await
        .map_err(|_| ApiError::internal())?;

    // Update the router index
    let mut router: tokio::sync::RwLockWriteGuard<'_, StubRouter> = state.router.write().await;
    router.add_stub(&stub);

    // Publish event
    let event = serde_json::json!({
        "type": "stub_created",
        "data": { "id": stub.id.to_string(), "name": stub.name }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok((StatusCode::CREATED, Json(stub)))
}

pub async fn update_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
    Json(mut stub): Json<StubMapping>,
) -> Result<Json<StubMapping>, ApiError> {
    // Verify exists
    let existing = state
        .storage
        .stubs
        .get(&id)
        .await
        .map_err(|_| ApiError::internal())?
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "stub not found"))?;

    // Reject unsupported patterns/features like create_stub does, but
    // grandfather anything the stored stub already carries (it may predate
    // this validation) — otherwise such stubs could never be edited at all.
    // A grandfathered feature stays ignored at serve time, same as before.
    let existing_patterns = existing.request.unsupported_patterns();
    if let Some(unsupported) = stub
        .request
        .unsupported_patterns()
        .into_iter()
        .find(|p| !existing_patterns.contains(p))
    {
        tracing::warn!(
            "Rejected stub update with unimplemented pattern type: {}",
            unsupported
        );
        return Err(ApiError::unprocessable(format!(
            "request pattern uses {unsupported}, which is not implemented yet"
        )));
    }
    let existing_features = existing.response.unsupported_features();
    if let Some(unsupported) = stub
        .response
        .unsupported_features()
        .into_iter()
        .find(|f| !existing_features.contains(f))
    {
        tracing::warn!(
            "Rejected stub update with unimplemented response feature: {}",
            unsupported
        );
        return Err(ApiError::unprocessable(format!(
            "response uses {unsupported}, which is not implemented yet"
        )));
    }

    stub.id = id;
    stub.created_at = existing.created_at;
    stub.updated_at = chrono::Utc::now();
    stub.hit_count = existing.hit_count;
    // Preserve match history — clients don't send last_hit_at on update.
    stub.last_hit_at = existing.last_hit_at;

    state
        .storage
        .stubs
        .update(&stub)
        .await
        .map_err(|_| ApiError::internal())?;

    // Update router: remove old, add new
    let mut router: tokio::sync::RwLockWriteGuard<'_, StubRouter> = state.router.write().await;
    router.remove_stub(&existing);
    router.add_stub(&stub);

    // Publish event
    let event = serde_json::json!({
        "type": "stub_updated",
        "data": { "id": stub.id.to_string() }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok(Json(stub))
}

pub async fn delete_stub(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    let existing = state
        .storage
        .stubs
        .get(&id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    state
        .storage
        .stubs
        .delete(&id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let mut router: tokio::sync::RwLockWriteGuard<'_, StubRouter> = state.router.write().await;
    router.remove_stub(&existing);

    // Publish event
    let event = serde_json::json!({
        "type": "stub_deleted",
        "data": { "id": id.to_string() }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok(StatusCode::NO_CONTENT)
}

/// Maximum number of items accepted in a single batch create/delete request.
/// Larger imports should be split into multiple calls.
const MAX_BATCH_SIZE: usize = 1_000;

#[derive(serde::Deserialize)]
pub struct BatchCreateRequest {
    pub stubs: Vec<StubMapping>,
}

pub async fn create_batch(
    State(state): State<Arc<AdminState>>,
    Json(batch): Json<BatchCreateRequest>,
) -> Result<(StatusCode, Json<StubListResponse>), ApiError> {
    if batch.stubs.len() > MAX_BATCH_SIZE {
        return Err(ApiError::unprocessable(format!(
            "batch exceeds the maximum of {MAX_BATCH_SIZE} stubs; split the import into multiple calls"
        )));
    }
    if let Some((index, unsupported)) = batch.stubs.iter().enumerate().find_map(|(i, s)| {
        s.request
            .first_unsupported_pattern()
            .or_else(|| s.response.first_unsupported())
            .map(|u| (i, u))
    }) {
        tracing::warn!(
            "Rejected stub batch: stub at index {} uses unimplemented feature: {}",
            index,
            unsupported
        );
        return Err(ApiError::unprocessable(format!(
            "stub at index {index} uses {unsupported}, which is not implemented yet"
        )));
    }
    let mut stubs = batch.stubs;
    let now = chrono::Utc::now();

    for stub in &mut stubs {
        if stub.id == Uuid::nil() {
            stub.id = Uuid::new_v4();
        }
        stub.created_at = now;
        stub.updated_at = now;
    }

    state
        .storage
        .stubs
        .insert_batch(&stubs)
        .await
        .map_err(|_| ApiError::internal())?;

    let mut router: tokio::sync::RwLockWriteGuard<'_, StubRouter> = state.router.write().await;
    for stub in &stubs {
        router.add_stub(stub);
    }

    // Publish events for each created stub
    for stub in &stubs {
        let event = serde_json::json!({
            "type": "stub_created",
            "data": { "id": stub.id.to_string(), "name": stub.name }
        });
        let _ = state.event_tx.send(event.to_string());
    }

    let total = stubs.len() as u64;
    Ok((StatusCode::CREATED, Json(StubListResponse { stubs, total })))
}

#[derive(serde::Deserialize)]
pub struct BatchDeleteRequest {
    pub ids: Vec<Uuid>,
}

#[derive(serde::Serialize)]
pub struct BatchDeleteResponse {
    pub deleted: u64,
}

pub async fn delete_batch(
    State(state): State<Arc<AdminState>>,
    Json(batch): Json<BatchDeleteRequest>,
) -> Result<Json<BatchDeleteResponse>, StatusCode> {
    if batch.ids.len() > MAX_BATCH_SIZE {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    // Delete from storage FIRST. If this fails we return 500 without having
    // touched the in-memory router, keeping the two in sync (see MP-006).
    let deleted = state
        .storage
        .stubs
        .delete_batch(&batch.ids)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Storage delete succeeded — now remove from the router index.
    let mut router: tokio::sync::RwLockWriteGuard<'_, StubRouter> = state.router.write().await;
    for id in &batch.ids {
        router.remove_stub_by_id(id);
    }
    drop(router);

    // Publish events for each deleted stub
    for id in &batch.ids {
        let event = serde_json::json!({
            "type": "stub_deleted",
            "data": { "id": id.to_string() }
        });
        let _ = state.event_tx.send(event.to_string());
    }

    Ok(Json(BatchDeleteResponse { deleted }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockpilot_core::matching::request_matcher::{HttpMethod, RequestPattern, UrlPattern};
    use mockpilot_core::stub::StubMapping;
    use std::collections::HashMap;

    fn make_stub(name: &str, path: &str) -> StubMapping {
        StubMapping {
            id: Uuid::new_v4(),
            name: Some(name.to_string()),
            priority: 5,
            request: RequestPattern {
                method: Some(HttpMethod::Get),
                url: UrlPattern::UrlPath(path.to_string()),
                headers: HashMap::new(),
                query_params: HashMap::new(),
                cookies: HashMap::new(),
                body_patterns: vec![],
                path_params: HashMap::new(),
            },
            response: Default::default(),
            scenario: None,
            metadata: HashMap::new(),
            persistent: true,
            insertion_index: 0,
            hit_count: 0,
            last_hit_at: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn test_stub_list_response_serialization() {
        let stub = make_stub("Test Stub", "/api/test");
        let response = StubListResponse {
            stubs: vec![stub],
            total: 1,
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["total"], 1);
        assert_eq!(json["stubs"].as_array().unwrap().len(), 1);
        assert!(json["stubs"][0]["name"].as_str().unwrap() == "Test Stub");
    }

    #[test]
    fn test_stub_list_response_empty() {
        let response = StubListResponse {
            stubs: vec![],
            total: 0,
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["total"], 0);
        assert!(json["stubs"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_stub_mapping_json_roundtrip() {
        let stub = make_stub("Roundtrip", "/api/roundtrip");
        let json_str = serde_json::to_string(&stub).unwrap();
        let deserialized: StubMapping = serde_json::from_str(&json_str).unwrap();
        assert_eq!(deserialized.id, stub.id);
        assert_eq!(deserialized.name, Some("Roundtrip".to_string()));
    }

    #[test]
    fn test_stub_nil_id_detection() {
        let stub = StubMapping {
            id: Uuid::nil(),
            name: Some("Nil ID".to_string()),
            priority: 5,
            request: RequestPattern {
                method: Some(HttpMethod::Post),
                url: UrlPattern::UrlPath("/api/nil".to_string()),
                headers: HashMap::new(),
                query_params: HashMap::new(),
                cookies: HashMap::new(),
                body_patterns: vec![],
                path_params: HashMap::new(),
            },
            response: Default::default(),
            scenario: None,
            metadata: HashMap::new(),
            persistent: true,
            insertion_index: 0,
            hit_count: 0,
            last_hit_at: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };
        assert_eq!(stub.id, Uuid::nil());
    }

    #[test]
    fn test_batch_create_request_deserialization() {
        // Build stubs programmatically to get correct JSON shape
        let stub1 = make_stub("Stub One", "/api/one");
        let stub2 = make_stub("Stub Two", "/api/two");
        let batch_json = serde_json::json!({
            "stubs": [
                serde_json::to_value(&stub1).unwrap(),
                serde_json::to_value(&stub2).unwrap(),
            ]
        });
        let batch: BatchCreateRequest = serde_json::from_value(batch_json).unwrap();
        assert_eq!(batch.stubs.len(), 2);
        assert_eq!(batch.stubs[0].name, Some("Stub One".to_string()));
        assert_eq!(batch.stubs[1].name, Some("Stub Two".to_string()));
    }

    #[test]
    fn test_batch_delete_request_deserialization() {
        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        let json = serde_json::json!({
            "ids": [id1.to_string(), id2.to_string()]
        });
        let batch: BatchDeleteRequest = serde_json::from_value(json).unwrap();
        assert_eq!(batch.ids.len(), 2);
        assert_eq!(batch.ids[0], id1);
        assert_eq!(batch.ids[1], id2);
    }

    #[test]
    fn test_batch_delete_response_serialization() {
        let response = BatchDeleteResponse { deleted: 5 };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["deleted"], 5);
    }
}
