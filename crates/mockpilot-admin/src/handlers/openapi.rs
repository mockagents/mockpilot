use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::matching::StubRouter;
use mockpilot_core::stub::StubMapping;
use std::sync::Arc;

use crate::routes::AdminState;

#[derive(serde::Deserialize)]
pub struct OpenApiImportRequest {
    /// The OpenAPI spec content (JSON or YAML string)
    pub spec: String,
}

#[derive(serde::Serialize)]
pub struct OpenApiImportResponse {
    pub stubs_created: usize,
    pub stubs: Vec<StubMapping>,
}

pub async fn import_openapi(
    State(state): State<Arc<AdminState>>,
    Json(request): Json<OpenApiImportRequest>,
) -> Result<(StatusCode, Json<OpenApiImportResponse>), (StatusCode, String)> {
    // Parse and generate stubs from OpenAPI spec
    let stubs = mockpilot_openapi::import_from_string(&request.spec).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            format!("Failed to parse OpenAPI spec: {}", e),
        )
    })?;

    let stubs_created = stubs.len();

    // Store all generated stubs
    state
        .storage
        .stubs
        .insert_batch(&stubs)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to store stubs: {}", e),
            )
        })?;

    // Update the router index
    let mut router: tokio::sync::RwLockWriteGuard<'_, StubRouter> = state.router.write().await;
    for stub in &stubs {
        router.add_stub(stub);
    }

    Ok((
        StatusCode::CREATED,
        Json(OpenApiImportResponse {
            stubs_created,
            stubs,
        }),
    ))
}
