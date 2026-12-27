use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use mockpilot_admin::routes::{admin_router, AdminState};
use mockpilot_core::{
    contract::Contract,
    matching::StubRouter,
    recording::{RecordingProcessor, RecordingState},
    scenario::Scenario,
    stub::{FaultType, StubMapping},
};
use mockpilot_plugin::PluginRegistry;
use mockpilot_storage::{
    memory::create_memory_storage,
    sqlite::create_sqlite_storage,
    traits::{StorageError, StorageResult},
    ContractStore, Storage,
};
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
    application_with_storage(create_memory_storage())
}
fn application_with_storage(storage: Storage) -> (Router, Arc<AdminState>) {
    let (event_tx, _) = broadcast::channel(16);
    let state = Arc::new(AdminState {
        storage: Arc::new(storage),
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

#[tokio::test]
async fn invalid_openapi_parameter_after_valid_operation_does_not_partially_import() {
    let (app, state) = application();
    let (status, original) = call(&app, "POST", "/stubs", fixture("createStub")).await;
    assert_eq!(status, StatusCode::CREATED);
    let input = json!({"openapi":"3.0.3", "info":{"title":"invalid import", "version":"1"},
    "paths":{
        "/first":{"get":{"responses":{"200":{"description":"ok"}}}},
        "/second":{"get":{"parameters":[{"name":"limit", "in":"query", "schema":{"type":"string", "pattern":"["}}],
            "responses":{"200":{"description":"ok"}}}}
    }});
    let (status, error) = call(
        &app,
        "POST",
        "/openapi/import",
        json!({"spec":input.to_string()}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    assert!(error["text"].as_str().unwrap().contains("limit"));
    let persisted = state.storage.stubs.get_all().await.unwrap();
    assert_eq!(persisted.len(), 1);
    assert_eq!(serde_json::to_value(&persisted[0]).unwrap(), original);
    let request = mockpilot_core::matching::request_matcher::IncomingRequest {
        method: mockpilot_core::matching::HttpMethod::Get,
        url: "/first".into(),
        headers: Default::default(),
        query_params: Default::default(),
        cookies: Default::default(),
        body: None,
    };
    assert!(state
        .router
        .read()
        .await
        .find_candidates(&request)
        .is_empty());
}

async fn assert_rejected_import_keeps_existing_stub(
    app: &Router,
    state: &Arc<AdminState>,
    original: &Value,
    spec: &str,
    expected: StatusCode,
) {
    let (status, error) = call(app, "POST", "/openapi/import", json!({"spec":spec})).await;
    assert_eq!(status, expected, "{error}");
    let persisted = state.storage.stubs.get_all().await.unwrap();
    assert_eq!(persisted.len(), 1);
    assert_eq!(&serde_json::to_value(&persisted[0]).unwrap(), original);
    let mut request = mockpilot_core::matching::request_matcher::IncomingRequest {
        method: mockpilot_core::matching::HttpMethod::Get,
        url: "/api/hello".into(),
        headers: Default::default(),
        query_params: Default::default(),
        cookies: Default::default(),
        body: None,
    };
    let router = state.router.read().await;
    assert_eq!(router.find_candidates(&request), vec![persisted[0].id]);
    for path in ["/atomic-first", "/atomic-second/42"] {
        request.url = path.into();
        assert!(router.find_candidates(&request).is_empty(), "{path}");
    }
}

fn atomic_import_spec(second: Value) -> Value {
    json!({
        "openapi":"3.0.3", "info":{"title":"atomic","version":"1"},
        "paths":{
            "/atomic-first":{"get":{"operationId":"write-first","responses":{"200":{"description":"ok"}}}},
            "/atomic-second/{id}":second
        }
    })
}

#[tokio::test]
async fn malformed_document_and_unresolved_response_preserve_memory_and_sqlite() {
    let database = ResetTestDatabase::new();
    for storage in [
        create_memory_storage(),
        create_sqlite_storage(database.0.to_str().unwrap()).unwrap(),
    ] {
        let (app, state) = application_with_storage(storage);
        let (status, _) = call(&app, "POST", "/stubs", fixture("createStub")).await;
        assert_eq!(status, StatusCode::CREATED);
        let original =
            serde_json::to_value(&state.storage.stubs.get_all().await.unwrap()[0]).unwrap();
        let invalid = atomic_import_spec(json!({
            "get":{"responses":{"200":{"$ref":"#/components/responses/Missing"}}}
        }));
        let invalid = invalid.to_string();
        for spec in ["openapi: [", invalid.as_str()] {
            assert_rejected_import_keeps_existing_stub(
                &app,
                &state,
                &original,
                spec,
                StatusCode::BAD_REQUEST,
            )
            .await;
        }
    }
    let reopened = create_sqlite_storage(database.0.to_str().unwrap()).unwrap();
    assert_eq!(reopened.stubs.count().await.unwrap(), 1);
}

#[tokio::test]
async fn sqlite_write_failure_rolls_back_the_whole_import_and_preserves_router() {
    let database = ResetTestDatabase::new();
    let original;
    {
        let storage = create_sqlite_storage(database.0.to_str().unwrap()).unwrap();
        let (app, state) = application_with_storage(storage);
        let (status, _) = call(&app, "POST", "/stubs", fixture("createStub")).await;
        assert_eq!(status, StatusCode::CREATED);
        original =
            serde_json::to_value(&state.storage.stubs.get_all().await.unwrap()[0]).unwrap();

        // Fail the second insert in the actual SQLite batch after the first
        // succeeds. The trigger is scoped to this exclusively owned test DB.
        {
            let connection = rusqlite::Connection::open(&database.0).unwrap();
            connection
                .execute_batch(
                    "CREATE TRIGGER reject_second_import BEFORE INSERT ON stubs
                     WHEN NEW.name = 'write-second'
                     BEGIN SELECT RAISE(ABORT, 'injected second write failure'); END;",
                )
                .unwrap();
        }
        let spec = atomic_import_spec(json!({
            "get":{"operationId":"write-second","responses":{"200":{"description":"ok"}}}
        }));
        assert_rejected_import_keeps_existing_stub(
            &app,
            &state,
            &original,
            &spec.to_string(),
            StatusCode::INTERNAL_SERVER_ERROR,
        )
        .await;

        // Remove only our trigger, then prove the same import is retryable.
        rusqlite::Connection::open(&database.0)
            .unwrap()
            .execute_batch("DROP TRIGGER reject_second_import;")
            .unwrap();
        let (status, response) = call(
            &app,
            "POST",
            "/openapi/import",
            json!({"spec":spec.to_string()}),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{response}");
        assert_eq!(response["stubs_created"], 2);
        assert_eq!(state.storage.stubs.count().await.unwrap(), 3);
    }
    let reopened = create_sqlite_storage(database.0.to_str().unwrap()).unwrap();
    let persisted = reopened.stubs.get_all().await.unwrap();
    assert_eq!(persisted.len(), 3);
    assert!(persisted
        .iter()
        .any(|stub| serde_json::to_value(stub).unwrap() == original));
}

#[tokio::test]
async fn imported_parameters_govern_real_http_handler_requests() {
    use axum::{
        extract::State,
        http::{HeaderMap, Method},
        response::IntoResponse,
    };
    use mockpilot_protocol::http::handler::{AppState, HttpHandler};
    let (app, state) = application();
    let input = json!({"openapi":"3.0.3", "info":{"title":"wire import", "version":"1"},
        "paths":{"/users/{id}":{"get":{
            "parameters":[
                {"name":"name", "in":"query", "required":true, "schema":{"type":"string", "enum":["John Doe"]}},
                {"name":"extra", "in":"query", "schema":{"type":"boolean"}},
                {"name":"X-Tenant", "in":"header", "required":true, "schema":{"type":"string", "enum":["acme"]}}
            ], "responses":{"200":{"description":"ok"}}}}}});
    assert_eq!(
        call(
            &app,
            "POST",
            "/openapi/import",
            json!({"spec":input.to_string()})
        )
        .await
        .0,
        StatusCode::CREATED
    );
    let mock_state = Arc::new(AppState {
        storage: state.storage.clone(),
        router: state.router.clone(),
        template_engine: Arc::new(mockpilot_core::template::TemplateEngine::new()),
        recording_state: state.recording_state.clone(),
        recording_processor: state.recording_processor.clone(),
        http_client: Default::default(),
        journal_max_entries: 20,
    });
    for (uri, tenant, expected) in [
        ("/users/42?name=John%20Doe", Some("acme"), StatusCode::OK),
        (
            "/users/42?name=John+Doe&extra=true",
            Some("acme"),
            StatusCode::OK,
        ),
        (
            "/users/42?name=John%20Doe&extra=false",
            Some("acme"),
            StatusCode::OK,
        ),
        ("/users/42", Some("acme"), StatusCode::NOT_FOUND),
        ("/users/42?name=Jane", Some("acme"), StatusCode::NOT_FOUND),
        (
            "/users/42?name=John%20Doe&extra=invalid",
            Some("acme"),
            StatusCode::NOT_FOUND,
        ),
        (
            "/users/42?name=John%20Doe",
            Some("other"),
            StatusCode::NOT_FOUND,
        ),
        ("/users/42?name=John%20Doe", None, StatusCode::NOT_FOUND),
    ] {
        let mut headers = HeaderMap::new();
        if let Some(tenant) = tenant {
            headers.insert("X-Tenant", tenant.parse().unwrap());
        }
        let response = HttpHandler::handle_request(
            State(mock_state.clone()),
            Method::GET,
            uri.parse().unwrap(),
            headers,
            Default::default(),
        )
        .await
        .into_response();
        assert_eq!(response.status(), expected, "{uri} tenant={tenant:?}");
    }
}

async fn assert_confirmed_reset_clears_contracts_and_retains_initial_scenarios(
    app: &Router,
    state: &Arc<AdminState>,
) {
    let (status, stub) = call(app, "POST", "/stubs", fixture("createStub")).await;
    assert_eq!(status, StatusCode::CREATED);
    let mut contracts = Vec::new();
    for name in ["Consumer one", "Consumer two"] {
        let (status, contract) = call(
            app,
            "POST",
            "/contracts",
            json!({
                "id": Uuid::new_v4(), "name": name, "interactions": [],
                "createdAt": "2026-12-26T00:00:00Z"
            }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{contract}");
        contracts.push(contract);
    }
    let mut scenario = Scenario::new("reset-flow");
    scenario.namespace = Some("reset-test".to_string());
    scenario.transition_to("Advanced");
    state
        .storage
        .scenarios
        .create_or_update(&scenario)
        .await
        .unwrap();

    for path in ["/reset", "/reset?confirm=false"] {
        let (status, error) = call(app, "POST", path, Value::Null).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(error["error"].as_str().unwrap().contains("confirm=true"));
        assert!(error["error"].as_str().unwrap().contains("contracts"));
        let stub_path = format!("/stubs/{}", stub["id"].as_str().unwrap());
        assert_eq!(call(app, "GET", &stub_path, Value::Null).await.1, stub);
        for contract in &contracts {
            let path = format!("/contracts/{}", contract["id"].as_str().unwrap());
            let (status, fetched) = call(app, "GET", &path, Value::Null).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(&fetched, contract);
        }
        let (status, scenarios) = call(app, "GET", "/scenarios", Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(scenarios["scenarios"], json!([scenario]));
    }

    let (status, body) = call(app, "POST", "/reset?confirm=true", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, Value::Null);
    let (status, remaining) = call(app, "GET", "/contracts", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(remaining["contracts"], json!([]));
    assert_eq!(remaining["total"], 0);
    for contract in &contracts {
        let path = format!("/contracts/{}", contract["id"].as_str().unwrap());
        assert_eq!(
            call(app, "GET", &path, Value::Null).await.0,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        call(app, "GET", "/stubs", Value::Null).await.1["stubs"],
        json!([])
    );
    let (status, scenarios) = call(app, "GET", "/scenarios", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let remaining = scenarios["scenarios"].as_array().unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0]["name"], scenario.name);
    assert_eq!(
        remaining[0]["namespace"],
        scenario.namespace.as_deref().unwrap()
    );
    assert_eq!(
        remaining[0]["states"],
        serde_json::to_value(&scenario.states).unwrap()
    );
    assert_eq!(remaining[0]["currentState"], Scenario::STARTED);
}

#[tokio::test]
async fn confirmed_reset_deletes_contracts_and_resets_memory_scenarios() {
    let (app, state) = application();
    assert_confirmed_reset_clears_contracts_and_retains_initial_scenarios(&app, &state).await;
}

struct ResetTestDatabase(std::path::PathBuf);
impl ResetTestDatabase {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("mockpilot-reset-{}.db", Uuid::new_v4()));
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        Self(path)
    }
}
impl Drop for ResetTestDatabase {
    fn drop(&mut self) {
        // Only this test's exclusively created database and SQLite sidecars.
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{}", self.0.display(), suffix));
        }
    }
}

#[tokio::test]
async fn confirmed_reset_deletes_sqlite_contracts_durably_and_retains_scenarios() {
    let database = ResetTestDatabase::new();
    {
        let storage = create_sqlite_storage(database.0.to_str().unwrap()).unwrap();
        let (app, state) = application_with_storage(storage);
        assert_confirmed_reset_clears_contracts_and_retains_initial_scenarios(&app, &state).await;
    }
    let reopened = create_sqlite_storage(database.0.to_str().unwrap()).unwrap();
    assert!(reopened.contracts.get_all().await.unwrap().is_empty());
    assert!(reopened.stubs.get_all().await.unwrap().is_empty());
    let scenarios = reopened.scenarios.get_all().await.unwrap();
    assert_eq!(scenarios.len(), 1);
    assert_eq!(scenarios[0].name, "reset-flow");
    assert_eq!(scenarios[0].current_state, Scenario::STARTED);
}

struct FailingResetContractStore {
    fail_listing: bool,
}
#[async_trait::async_trait]
impl ContractStore for FailingResetContractStore {
    async fn get(&self, _: &Uuid) -> StorageResult<Option<Contract>> {
        Err(StorageError::Database("private-store-detail".to_string()))
    }
    async fn get_all(&self) -> StorageResult<Vec<Contract>> {
        if self.fail_listing {
            return Err(StorageError::Database("private-store-detail".to_string()));
        }
        Ok(vec![Contract {
            id: Uuid::new_v4(),
            name: "Deletion failure".to_string(),
            interactions: vec![],
            source_url: None,
            created_at: chrono::Utc::now(),
        }])
    }
    async fn insert(&self, _: &Contract) -> StorageResult<()> {
        Err(StorageError::Database("private-store-detail".to_string()))
    }
    async fn delete(&self, _: &Uuid) -> StorageResult<bool> {
        Err(StorageError::Database("private-store-detail".to_string()))
    }
}

#[tokio::test]
async fn reset_contract_storage_errors_are_reported_before_clearing_stubs() {
    for fail_listing in [true, false] {
        let mut storage = create_memory_storage();
        storage.contracts = Box::new(FailingResetContractStore { fail_listing });
        let (app, state) = application_with_storage(storage);
        assert_eq!(
            call(&app, "POST", "/stubs", fixture("createStub")).await.0,
            StatusCode::CREATED
        );
        let (status, error) = call(&app, "POST", "/reset?confirm=true", Value::Null).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{error}");
        assert!(error["error"].is_string());
        assert!(!error.to_string().contains("private-store-detail"));
        assert_eq!(state.storage.stubs.get_all().await.unwrap().len(), 1);
    }
}
