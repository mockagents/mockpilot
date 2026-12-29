use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use mockpilot_admin::routes::{admin_router, AdminState};
use mockpilot_core::{
    contract::Contract,
    matching::StubRouter,
    recording::{RecordedInteraction, RecordingProcessor, RecordingState},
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
        original = serde_json::to_value(&state.storage.stubs.get_all().await.unwrap()[0]).unwrap();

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

// A failed reset must preserve the processor's session-only redaction and
// dedup history, not just the public RecordingState and storage snapshot.
async fn seed_rollback_recording(state: &AdminState) -> RecordedInteraction {
    use mockpilot_core::journal::{RecordedRequest, RecordedResponse};
    let interaction = RecordedInteraction {
        request: RecordedRequest {
            url: "/rollback-recording-probe".into(),
            method: "GET".into(),
            headers: [
                ("x-session-secret".into(), "synthetic".into()),
                ("x-control".into(), "kept".into()),
            ]
            .into(),
            query_params: Default::default(),
            body: None,
        },
        response: RecordedResponse {
            status: 200,
            headers: [
                ("x-session-secret".into(), "synthetic".into()),
                ("x-control".into(), "kept".into()),
            ]
            .into(),
            body: None,
        },
        recorded_at: chrono::Utc::now(),
    };
    let mut processor = state.recording_processor.write().await;
    let generated = processor.process(&interaction).unwrap();
    assert!(!generated.request.headers.contains_key("x-session-secret"));
    assert!(generated.request.headers.contains_key("x-control"));
    interaction
}

async fn assert_rollback_recording(state: &AdminState, interaction: &RecordedInteraction) {
    let mut processor = state.recording_processor.write().await;
    assert!(
        processor.process(interaction).is_none(),
        "dedup lost on failed reset"
    );
    let mut request = interaction.request.clone();
    let mut response = interaction.response.clone();
    processor.redact_journal_headers(&mut request, &mut response);
    assert!(!request.headers.contains_key("x-session-secret"));
    assert!(!response.headers.contains_key("x-session-secret"));
    assert!(request.headers.contains_key("x-control"));
    assert!(response.headers.contains_key("x-control"));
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
        assert_eq!(
            call(
                &app,
                "POST",
                "/recording/start",
                json!({
                    "targetUrl": "https://example.com",
                    "sensitiveHeaders": ["X-Session-Secret"]
                }),
            )
            .await
            .0,
            StatusCode::OK
        );
        let interaction = seed_rollback_recording(&state).await;
        let mut events = state.event_tx.subscribe();
        let generation = state.storage.isolation.subscribe();
        let (status, error) = call(&app, "POST", "/reset?confirm=true", Value::Null).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{error}");
        assert!(state.recording_state.read().await.active);
        assert!(!generation.has_changed().unwrap());
        assert_rollback_recording(&state, &interaction).await;
        assert!(matches!(
            events.try_recv(),
            Err(broadcast::error::TryRecvError::Empty)
        ));
        assert!(error["error"].is_string());
        assert!(!error.to_string().contains("private-store-detail"));
        assert_eq!(state.storage.stubs.get_all().await.unwrap().len(), 1);
    }
}

// PLAN-09: use the production admin Router and HTTP handler with the same
// Storage, router and recording objects, just as both real listeners do.
fn mock_state(state: &Arc<AdminState>) -> Arc<mockpilot_protocol::http::handler::AppState> {
    Arc::new(mockpilot_protocol::http::handler::AppState {
        storage: state.storage.clone(),
        router: state.router.clone(),
        template_engine: Arc::new(mockpilot_core::template::TemplateEngine::new()),
        recording_state: state.recording_state.clone(),
        recording_processor: state.recording_processor.clone(),
        http_client: Default::default(),
        journal_max_entries: 100,
    })
}

async fn mock_get(
    state: Arc<mockpilot_protocol::http::handler::AppState>,
    path: &str,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    mockpilot_protocol::http::handler::HttpHandler::handle_request(
        axum::extract::State(state),
        axum::http::Method::GET,
        path.parse().unwrap(),
        headers,
        Default::default(),
    )
    .await
}

#[tokio::test]
async fn journal_near_misses_follow_the_selected_event_and_current_patterns() {
    let (app, state) = application();
    let mock = mock_state(&state);
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("cookie", "lang=en; region=eu".parse().unwrap());
    let response = mock_get(mock.clone(), "/api/hello", headers).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let id = state.storage.journal.get_recent(1, 0).await.unwrap()[0].id;
    let path = format!("/journal/{id}/near-misses");
    assert_eq!(
        call(&app, "GET", &path, Value::Null).await.1,
        json!({"closestStubs":[]})
    );

    let mut stub = fixture("createStub");
    stub["request"]["cookies"] = json!({"region":{"type":"EqualTo","value":"eu"}});
    stub["request"]["headers"] = json!({"x-mode":{"type":"Present"}});
    let (status, created) = call(&app, "POST", "/stubs", stub).await;
    assert_eq!(status, StatusCode::CREATED);
    let mut sibling = fixture("createStub");
    sibling["request"]["url"]["value"] = json!("/api/sibling");
    let (_, sibling) = call(&app, "POST", "/stubs", sibling).await;
    for suffix in ["a", "b", "c"] {
        let mut stub = fixture("createStub");
        stub["request"]["url"]["value"] = json!(format!("/{suffix}"));
        assert_eq!(
            call(&app, "POST", "/stubs", stub).await.0,
            StatusCode::CREATED
        );
    }
    // More recent traffic must not change which request is inspected.
    assert_eq!(
        mock_get(mock, "/a", Default::default()).await.status(),
        StatusCode::OK
    );
    let matched_id = state.storage.journal.get_recent(1, 0).await.unwrap()[0].id;
    let matched_path = format!("/journal/{matched_id}/near-misses");
    assert_eq!(
        call(&app, "GET", &matched_path, Value::Null).await.1,
        json!({"closestStubs":[]})
    );

    let (status, details) = call(&app, "GET", &path, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(details["closestStubs"].as_array().unwrap().len(), 3);
    assert_eq!(details["closestStubs"][1]["stubId"], sibling["id"]);
    let first = &details["closestStubs"][0];
    assert_eq!(first["stubId"], created["id"]);
    let fields = first["matchResult"]["sub_results"].as_array().unwrap();
    assert!(fields
        .iter()
        .any(|f| f["field_name"] == "cookie:region" && f["result"]["is_exact"] == true));
    assert!(fields
        .iter()
        .any(|f| f["field_name"] == "header:x-mode" && f["result"]["is_exact"] == false));
    let (_, batch) = call(&app, "GET", "/near-misses", Value::Null).await;
    assert_eq!(
        batch["nearMisses"][0]["closestStubs"],
        details["closestStubs"]
    );

    state.storage.journal.clear().await.unwrap();
    assert_eq!(
        call(&app, "GET", &path, Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
}

async fn seed_reset_state(app: &Router, state: &AdminState) {
    use mockpilot_core::stub::{
        graphql::GraphqlStub, grpc::GrpcStub, sse::SseStub, websocket::WebSocketStub,
        ResponseDefinition,
    };
    let mut stub = fixture("createStub");
    stub["scenario"] = json!({"name":"isolation", "newState":"Advanced"});
    assert_eq!(
        call(app, "POST", "/stubs", stub).await.0,
        StatusCode::CREATED
    );
    let mut scenario = Scenario::new("isolation");
    scenario.namespace = Some("preserved-namespace".into());
    scenario
        .states
        .push(mockpilot_core::scenario::ScenarioState {
            name: "Advanced".into(),
            description: Some("Retain definition".into()),
            position: None,
        });
    scenario.timeout = Some(mockpilot_core::scenario::ScenarioTimeout {
        duration_seconds: 3600,
        target_state: "Advanced".into(),
    });
    scenario.transition_to("Advanced");
    state
        .storage
        .scenarios
        .create_or_update(&scenario)
        .await
        .unwrap();
    assert_eq!(
        call(
            app,
            "POST",
            "/contracts",
            json!({
                "id": Uuid::new_v4(), "name":"isolation contract",
                "interactions":[], "createdAt":"2026-12-26T00:00:00Z"
            })
        )
        .await
        .0,
        StatusCode::CREATED
    );
    let mut sse = SseStub::new("/events".into());
    sse.repeat = true;
    sse.events.push(mockpilot_core::stub::sse::SseEvent {
        data: "old event".into(),
        delay_ms: 60_000,
        event_type: None,
        id: None,
    });
    state.storage.sse_stubs.insert(&sse).await.unwrap();
    let mut websocket = WebSocketStub::new("/socket".into());
    websocket.on_connect = Some("old-session".into());
    websocket
        .exchanges
        .push(mockpilot_core::stub::websocket::MessageExchange {
            request_pattern: mockpilot_core::matching::StringPattern::EqualTo("old-message".into()),
            response: "old-response".into(),
            delay_ms: Some(60_000),
        });
    state
        .storage
        .websocket_stubs
        .insert(&websocket)
        .await
        .unwrap();
    state
        .storage
        .graphql_stubs
        .insert(&GraphqlStub::new(ResponseDefinition::default()))
        .await
        .unwrap();
    state
        .storage
        .grpc_stubs
        .insert(&GrpcStub::new("Service".into(), "Method".into(), json!({})))
        .await
        .unwrap();
    assert_eq!(
        call(
            app,
            "POST",
            "/recording/start",
            json!({
                "targetUrl":"https://example.com", "urlFilters":["/proxy"],
                "sensitiveHeaders":["X-Session-Secret"]
            })
        )
        .await
        .0,
        StatusCode::OK
    );
}

async fn reset_snapshot(storage: &Storage) -> Value {
    json!({
        "stubs": storage.stubs.get_all().await.unwrap(),
        "journal": storage.journal.get_recent(100, 0).await.unwrap(),
        "contracts": storage.contracts.get_all().await.unwrap(),
        "scenarios": storage.scenarios.get_all().await.unwrap(),
        "sse": storage.sse_stubs.get_all().await.unwrap(),
        "ws": storage.websocket_stubs.get_all().await.unwrap(),
        "graphql": storage.graphql_stubs.get_all().await.unwrap(),
        "grpc": storage.grpc_stubs.get_all().await.unwrap(),
    })
}

async fn assert_reset_storage(storage: &Storage, before: &Value) {
    let after = reset_snapshot(storage).await;
    for key in [
        "stubs",
        "journal",
        "contracts",
        "sse",
        "ws",
        "graphql",
        "grpc",
    ] {
        assert_eq!(after[key], json!([]), "remaining {key}");
    }
    let mut expected = before["scenarios"].clone();
    expected[0]["currentState"] = json!("Started");
    expected[0]["lastTransitionAt"] = after["scenarios"][0]["lastTransitionAt"].clone();
    assert_eq!(after["scenarios"], expected);
}

async fn concurrent_reset(storage: Storage) -> Value {
    use mockpilot_core::journal::{RecordedRequest, RecordedResponse};
    use tokio::sync::Notify;
    use tokio::time::{timeout, Duration};
    let (app, state) = application_with_storage(storage);
    *state.recording_processor.write().await =
        RecordingProcessor::new(vec!["x-base-secret".into()], true);
    seed_reset_state(&app, &state).await;
    let mock = mock_state(&state);
    let before = reset_snapshot(&state.storage).await;
    // The repeating SSE response has already selected a stub, but has not
    // emitted its delayed event yet. Reset must terminate it without waiting.
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("accept", "text/event-stream".parse().unwrap());
    let sse = mock_get(mock.clone(), "/events", headers).await;
    assert_eq!(sse.status(), StatusCode::OK);

    // Establish a real upgraded mock WebSocket before reset, then leave an
    // exchange pending. Its old-generation journal must never reappear.
    use futures_util::{SinkExt, StreamExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let socket_url = format!("ws://{}/socket", listener.local_addr().unwrap());
    let socket_app = Router::new().route(
        "/socket",
        axum::routing::get({
            let storage = state.storage.clone();
            move |ws: axum::extract::ws::WebSocketUpgrade, uri: axum::http::Uri| {
                let storage = storage.clone();
                async move {
                    mockpilot_protocol::websocket::WebSocketHandler::try_handle(ws, storage, &uri)
                        .await
                        .unwrap()
                }
            }
        }),
    );
    let socket_task = tokio::spawn(async move { axum::serve(listener, socket_app).await.unwrap() });
    let (mut socket, _) = timeout(
        Duration::from_secs(10),
        tokio_tungstenite::connect_async(socket_url),
    )
    .await
    .unwrap()
    .unwrap();
    let message = timeout(Duration::from_secs(10), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(message.to_text().unwrap(), "old-session");
    socket
        .send(tokio_tungstenite::tungstenite::Message::Text(
            "old-message".into(),
        ))
        .await
        .unwrap();

    // A deliberately blocked local upstream gives a deterministic in-flight
    // recording request; no real public target or test sleep is involved.
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = format!("http://{}", listener.local_addr().unwrap());
    let upstream = Router::new().fallback({
        let entered = entered.clone();
        let release = release.clone();
        move || {
            let entered = entered.clone();
            let release = release.clone();
            async move {
                entered.notify_one();
                release.notified().await;
                "recorded"
            }
        }
    });
    let upstream_task = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    // Fixture-only injection bypasses public target validation; production
    // SSRF validation remains unchanged.
    state.recording_state.write().await.target_url = target;
    let pending = tokio::spawn(mock_get(mock.clone(), "/proxy", Default::default()));
    timeout(Duration::from_secs(10), entered.notified())
        .await
        .unwrap();
    // Client disconnect must not release admission while recording writes
    // are still pending in the admitted request.
    pending.abort();
    assert!(pending.await.unwrap_err().is_cancelled());
    assert!(
        state.storage.isolation.gate.try_write().is_err(),
        "cancelled caller released admitted proxy"
    );

    // Force a matched request to be admitted before reset by holding its
    // router lookup. Polling acquires admission synchronously then spawns it.
    let lookup = state.router.write().await;
    let matched = mock_get(mock.clone(), "/api/hello", Default::default());
    tokio::pin!(matched);
    assert!(futures_util::poll!(matched.as_mut()).is_pending());

    let mut events = state.event_tx.subscribe();
    let reset = call(&app, "POST", "/reset?confirm=true", Value::Null);
    tokio::pin!(reset);
    assert!(futures_util::poll!(reset.as_mut()).is_pending());
    // An admin mutation queued behind the reset belongs to the new generation.
    let mut new_stub = fixture("createStub");
    new_stub["request"]["url"]["value"] = json!("/new-generation");
    let create = call(&app, "POST", "/stubs", new_stub);
    tokio::pin!(create);
    assert!(futures_util::poll!(create.as_mut()).is_pending());

    drop(lookup);
    assert_eq!(
        timeout(Duration::from_secs(10), matched)
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    // The HTTP match has finished, but the blocked upstream alone still
    // prevents reset from completing even though its caller disconnected.
    assert!(futures_util::poll!(reset.as_mut()).is_pending());
    release.notify_one();
    assert_eq!(
        timeout(Duration::from_secs(10), reset).await.unwrap().0,
        StatusCode::OK
    );
    assert_reset_storage(&state.storage, &before).await;
    assert_eq!(
        serde_json::from_str::<Value>(&events.try_recv().unwrap()).unwrap(),
        json!({"type": "recording_stopped", "data": {"stubs_generated": 0}})
    );
    assert!(matches!(
        events.try_recv(),
        Err(broadcast::error::TryRecvError::Empty)
    ));
    let socket_result = timeout(Duration::from_secs(2), socket.next())
        .await
        .expect("old socket must terminate");
    assert!(matches!(
        socket_result,
        None | Some(Err(_)) | Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_)))
    ));
    assert_eq!(state.storage.journal.count().await.unwrap(), 0);
    socket_task.abort();
    let _ = socket_task.await;
    let recording = serde_json::to_value(&*state.recording_state.read().await).unwrap();
    assert_eq!(
        recording,
        serde_json::to_value(RecordingState::stopped()).unwrap()
    );
    assert!(
        timeout(Duration::from_secs(2), to_bytes(sse.into_body(), 1024))
            .await
            .unwrap()
            .unwrap()
            .is_empty()
    );

    // The proxy recorded /proxy before reset; dedup and session-level
    // redaction must be gone, independently of persisted stub deletion.
    let interaction = RecordedInteraction {
        request: RecordedRequest {
            url: "/proxy".into(),
            method: "GET".into(),
            headers: [
                ("x-session-secret".into(), "fixture".into()),
                ("x-base-secret".into(), "base fixture".into()),
            ]
            .into(),
            query_params: Default::default(),
            body: None,
        },
        response: RecordedResponse {
            status: 200,
            headers: Default::default(),
            body: None,
        },
        recorded_at: chrono::Utc::now(),
    };
    let generated = state
        .recording_processor
        .write()
        .await
        .process(&interaction)
        .expect("dedup reset");
    assert!(generated.request.headers.contains_key("x-session-secret"));
    assert!(!generated.request.headers.contains_key("x-base-secret"));
    assert_eq!(
        timeout(Duration::from_secs(10), create).await.unwrap().0,
        StatusCode::CREATED
    );
    assert_eq!(state.storage.stubs.count().await.unwrap(), 1);
    assert_eq!(
        mock_get(mock.clone(), "/api/hello", Default::default())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        mock_get(mock, "/new-generation", Default::default())
            .await
            .status(),
        StatusCode::OK
    );
    // Even if a reset client disconnects after admission, commit and
    // publication must finish together. Block publication on the router,
    // cancel the admitted caller, then let the reset proceed.
    let lookup = state.router.write().await;
    // Ignore the intervening stub_created notification from the new-generation
    // request; observe only the second reset.
    let mut events = state.event_tx.subscribe();
    let mut cancelled = Box::pin(call(&app, "POST", "/reset?confirm=true", Value::Null));
    assert!(futures_util::poll!(cancelled.as_mut()).is_pending());
    drop(cancelled);
    assert!(state.storage.isolation.gate.try_read().is_err());
    drop(lookup);
    assert_eq!(
        timeout(
            Duration::from_secs(10),
            call(&app, "GET", "/stubs", Value::Null)
        )
        .await
        .unwrap()
        .1["total"],
        0
    );
    assert_reset_storage(&state.storage, &before).await;
    // The second reset was already inactive, so it must not emit a duplicate
    // recording_stopped event even when its caller disconnects.
    assert!(matches!(
        events.try_recv(),
        Err(broadcast::error::TryRecvError::Empty)
    ));
    upstream_task.abort();
    let _ = upstream_task.await;
    before
}

#[tokio::test]
async fn plan09_memory_concurrent_recording_reset() {
    let before = concurrent_reset(create_memory_storage()).await;
    // Memory starts empty on a new instance, including scenario definitions.
    let clean = create_memory_storage();
    assert!(reset_snapshot(&clean)
        .await
        .as_object()
        .unwrap()
        .values()
        .all(|v| v == &json!([])));
    assert_eq!(before["scenarios"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn plan09_sqlite_concurrent_recording_reset_and_reopen() {
    let db = ResetTestDatabase::new();
    let before = concurrent_reset(create_sqlite_storage(db.0.to_str().unwrap()).unwrap()).await;
    let reopened = create_sqlite_storage(db.0.to_str().unwrap()).unwrap();
    assert_reset_storage(&reopened, &before).await;
    // Rebuild the same way as startup, then verify old HTTP stubs cannot serve.
    let (app, state) = application_with_storage(reopened);
    state
        .router
        .write()
        .await
        .rebuild(&state.storage.stubs.get_all().await.unwrap());
    assert_eq!(
        mock_get(mock_state(&state), "/api/hello", Default::default())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, "GET", "/recording/status", Value::Null).await.1,
        serde_json::to_value(RecordingState::stopped()).unwrap()
    );
}

async fn assert_failed_reset(app: &Router, state: &Arc<AdminState>, before: &Value) {
    let recording = serde_json::to_value(&*state.recording_state.read().await).unwrap();
    let session = state.storage.isolation.subscribe();
    let interaction = seed_rollback_recording(state).await;
    let mut events = state.event_tx.subscribe();
    let (status, message) = call(app, "POST", "/reset?confirm=true", Value::Null).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(message, json!({"error":"internal storage error"}));
    assert_eq!(&reset_snapshot(&state.storage).await, before);
    assert_eq!(
        serde_json::to_value(&*state.recording_state.read().await).unwrap(),
        recording
    );
    assert!(!session.has_changed().unwrap());
    assert_rollback_recording(state, &interaction).await;
    assert!(matches!(
        events.try_recv(),
        Err(broadcast::error::TryRecvError::Empty)
    ));
    // Actual matching, not just persisted contents: router is unchanged.
    assert_eq!(
        mock_get(mock_state(state), "/api/hello", Default::default())
            .await
            .status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn plan09_sqlite_late_failure_rolls_back_and_retry_survives_reopen() {
    let db = ResetTestDatabase::new();
    let before;
    {
        let (app, state) =
            application_with_storage(create_sqlite_storage(db.0.to_str().unwrap()).unwrap());
        seed_reset_state(&app, &state).await;
        assert_eq!(
            mock_get(mock_state(&state), "/api/hello", Default::default())
                .await
                .status(),
            StatusCode::OK
        );
        before = reset_snapshot(&state.storage).await;
        let conn = rusqlite::Connection::open(&db.0).unwrap();
        // Scenario update fails after every deletion; transaction must roll
        // back contracts, HTTP stubs, journal and all protocol stubs.
        conn.execute_batch(
            "CREATE TRIGGER fail_reset BEFORE UPDATE ON scenarios
            BEGIN SELECT RAISE(ABORT, 'injected late reset failure'); END;",
        )
        .unwrap();
        assert_failed_reset(&app, &state, &before).await;
        let rolled_back = create_sqlite_storage(db.0.to_str().unwrap()).unwrap();
        assert_eq!(
            reset_snapshot(&rolled_back).await,
            reset_snapshot(&state.storage).await
        );
        drop(rolled_back);
        conn.execute_batch("DROP TRIGGER fail_reset;").unwrap();
        assert_eq!(
            call(&app, "POST", "/reset?confirm=true", Value::Null)
                .await
                .0,
            StatusCode::OK
        );
        assert_reset_storage(&state.storage, &before).await;
    }
    assert_reset_storage(
        &create_sqlite_storage(db.0.to_str().unwrap()).unwrap(),
        &before,
    )
    .await;
}

#[cfg(feature = "postgres")]
#[tokio::test]
#[ignore = "requires owned disposable PostgreSQL and MOCKPILOT_TEST_POSTGRES_URL"]
async fn plan09_postgres_concurrent_reset_late_failure_and_reopen() {
    use mockpilot_storage::postgres::create_postgres_storage;
    use sqlx::postgres::PgPoolOptions;

    // All destructive checks use a new random schema (never public). The
    // explicit opt-in URL must still point to an owned disposable service.
    let url = std::env::var("MOCKPILOT_TEST_POSTGRES_URL").expect("disposable database URL");
    let root = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let schema = format!("plan09_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&root)
        .await
        .unwrap();
    let mut isolated = url::Url::parse(&url).unwrap();
    isolated
        .query_pairs_mut()
        .append_pair("options[search_path]", &schema);
    let isolated = isolated.as_str();
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(isolated)
        .await
        .unwrap();
    let actual: String = sqlx::query_scalar("SELECT current_schema()")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(actual, schema);

    let mut before = concurrent_reset(create_postgres_storage(isolated).await.unwrap()).await;
    let reopened = create_postgres_storage(isolated).await.unwrap();
    assert_reset_storage(&reopened, &before).await;
    {
        let (app, state) = application_with_storage(reopened);
        state
            .router
            .write()
            .await
            .rebuild(&state.storage.stubs.get_all().await.unwrap());
        assert_eq!(
            mock_get(mock_state(&state), "/api/hello", Default::default())
                .await
                .status(),
            StatusCode::NOT_FOUND
        );
        seed_reset_state(&app, &state).await;
        assert_eq!(
            mock_get(mock_state(&state), "/api/hello", Default::default())
                .await
                .status(),
            StatusCode::OK
        );
        before = reset_snapshot(&state.storage).await;
        sqlx::raw_sql(
            "CREATE FUNCTION reject_reset() RETURNS trigger LANGUAGE plpgsql AS
             $$ BEGIN RAISE EXCEPTION 'injected late reset failure'; END; $$;
             CREATE TRIGGER fail_reset BEFORE UPDATE ON scenarios
             FOR EACH ROW EXECUTE FUNCTION reject_reset();",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_failed_reset(&app, &state, &before).await;
        let rolled_back = create_postgres_storage(isolated).await.unwrap();
        assert_eq!(
            reset_snapshot(&rolled_back).await,
            reset_snapshot(&state.storage).await
        );
        drop(rolled_back);
        sqlx::raw_sql("DROP TRIGGER fail_reset ON scenarios; DROP FUNCTION reject_reset();")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            call(&app, "POST", "/reset?confirm=true", Value::Null)
                .await
                .0,
            StatusCode::OK
        );
        assert_reset_storage(&state.storage, &before).await;
    }
    let reopened = create_postgres_storage(isolated).await.unwrap();
    assert_reset_storage(&reopened, &before).await;
    drop(reopened);
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&root)
        .await
        .unwrap();
    root.close().await;
}

#[tokio::test]
async fn plan09_incomplete_admin_upload_does_not_hold_reset_gate() {
    let (app, state) = application();
    let request = Request::builder()
        .method("POST")
        .uri("/stubs")
        .header("content-type", "application/json")
        .body(Body::from_stream(futures_util::stream::pending::<
            Result<axum::body::Bytes, std::convert::Infallible>,
        >()))
        .unwrap();
    let mut upload = Box::pin(app.clone().oneshot(request));
    assert!(futures_util::poll!(upload.as_mut()).is_pending());
    assert!(state.storage.isolation.gate.try_write().is_ok());
    assert_eq!(
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            call(&app, "POST", "/reset?confirm=true", Value::Null)
        )
        .await
        .unwrap()
        .0,
        StatusCode::OK
    );
    drop(upload);
}
