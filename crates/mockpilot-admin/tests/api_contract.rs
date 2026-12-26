use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use mockpilot_admin::routes::{admin_router, AdminState};
use mockpilot_core::{
    matching::StubRouter,
    recording::{RecordingProcessor, RecordingState},
    stub::{FaultType, StubMapping},
};
use mockpilot_plugin::PluginRegistry;
use mockpilot_storage::memory::create_memory_storage;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use tower::ServiceExt;
use uuid::Uuid;

fn fixture(name: &str) -> Value {
    let fixtures: Value =
        serde_json::from_str(include_str!("../../../fixtures/admin-contract.json")).unwrap();
    fixtures[name].clone()
}
fn application() -> (Router, Arc<AdminState>) {
    let (event_tx, _) = broadcast::channel(16);
    let state = Arc::new(AdminState {
        storage: Arc::new(create_memory_storage()),
        router: Arc::new(RwLock::new(StubRouter::new())),
        recording_state: Arc::new(RwLock::new(RecordingState::stopped())),
        recording_processor: Arc::new(RwLock::new(RecordingProcessor::new(vec![], true))),
        event_tx,
        plugin_registry: Arc::new(RwLock::new(PluginRegistry::new("unused-test-plugins"))),
        admin_api_key: None,
        admin_allowed_origins: vec![],
    });
    (admin_router(state.clone()), state)
}
async fn call(app: &Router, method: &str, path: &str, payload: Value) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body)
            .unwrap_or_else(|_| json!({"text": String::from_utf8_lossy(&body)}))
    };
    (status, value)
}
#[tokio::test]
async fn documented_minimal_create_generates_and_persists_identifier() {
    let (app, state) = application();
    let (status, created) = call(&app, "POST", "/stubs", fixture("createStub")).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let id = Uuid::parse_str(created["id"].as_str().unwrap()).unwrap();
    assert!(!id.is_nil());
    assert_eq!(
        state
            .storage
            .stubs
            .get(&id)
            .await
            .unwrap()
            .unwrap()
            .name
            .as_deref(),
        Some("Native HTTP example")
    );
    let (status, fetched) = call(&app, "GET", &format!("/stubs/{id}"), Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["response"], created["response"]);
}
#[tokio::test]
async fn native_batch_envelopes_create_and_delete_records() {
    let (app, state) = application();
    let (status, created) = call(&app, "POST", "/stubs/batch", fixture("batchCreate")).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["total"], 2);
    let ids: Vec<Value> = created["stubs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].clone())
        .collect();
    assert_ne!(ids[0], ids[1]);
    let (status, deleted) = call(&app, "POST", "/stubs/batch/delete", json!({"ids": ids})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deleted["deleted"], 2);
    assert!(state.storage.stubs.get_all().await.unwrap().is_empty());
}
#[tokio::test]
async fn invalid_batch_has_no_partial_storage_changes() {
    let (app, state) = application();
    let mut payload = fixture("batchCreate");
    payload["stubs"][1]["response"]["body"] = json!({"type":"File", "value":"missing.txt"});
    let (status, error) = call(&app, "POST", "/stubs/batch", payload).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(error["error"].as_str().unwrap().contains("index 1"));
    assert!(state.storage.stubs.get_all().await.unwrap().is_empty());
}
#[tokio::test]
async fn reset_requires_confirmation_with_readable_error() {
    let (app, state) = application();
    assert_eq!(
        call(&app, "POST", "/stubs", fixture("createStub")).await.0,
        StatusCode::CREATED
    );
    let (status, error) = call(&app, "POST", "/reset", Value::Null).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error["error"].as_str().unwrap().contains("confirm=true"));
    assert_eq!(state.storage.stubs.get_all().await.unwrap().len(), 1);
    assert_eq!(
        call(&app, "POST", "/reset?confirm=true", Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    assert!(state.storage.stubs.get_all().await.unwrap().is_empty());
}
#[tokio::test]
async fn legacy_unsupported_features_can_be_edited_but_not_expanded() {
    let (app, state) = application();
    let mut legacy: StubMapping = serde_json::from_value(fixture("createStub")).unwrap();
    legacy.id = Uuid::new_v4();
    legacy.response.fault = Some(FaultType::EmptyResponse);
    state.storage.stubs.insert(&legacy).await.unwrap();
    state.router.write().await.add_stub(&legacy);
    let path = format!("/stubs/{}", legacy.id);
    let mut update = serde_json::to_value(&legacy).unwrap();
    update["name"] = json!("Edited legacy stub");
    assert_eq!(
        call(&app, "PUT", &path, update.clone()).await.0,
        StatusCode::OK
    );
    update["response"]["body"] = json!({"type":"File", "value":"new.txt"});
    let (status, error) = call(&app, "PUT", &path, update).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(error["error"]
        .as_str()
        .unwrap()
        .contains("ResponseBody::File"));
    assert_eq!(
        state
            .storage
            .stubs
            .get(&legacy.id)
            .await
            .unwrap()
            .unwrap()
            .name
            .as_deref(),
        Some("Edited legacy stub")
    );
}
#[tokio::test]
async fn openapi_envelope_and_result_casing_match_native_contract() {
    let (app, state) = application();
    let (status, result) = call(&app, "POST", "/openapi/import", fixture("openApiImport")).await;
    assert_eq!(status, StatusCode::CREATED, "{result}");
    assert_eq!(result["stubs_created"], 1);
    assert_eq!(state.storage.stubs.get_all().await.unwrap().len(), 1);
}
