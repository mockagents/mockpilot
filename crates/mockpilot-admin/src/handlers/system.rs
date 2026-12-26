use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use std::sync::Arc;

use crate::error::ApiError;
use crate::routes::AdminState;

/// Query params for the destructive `/reset` endpoint.
#[derive(serde::Deserialize)]
pub struct ResetQuery {
    /// Must be `true` to actually perform the reset.
    #[serde(default)]
    pub confirm: bool,
}

#[derive(serde::Serialize)]
pub struct HealthResponse {
    pub status: String,
}

pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
    })
}

#[derive(serde::Serialize)]
pub struct VersionResponse {
    pub version: String,
    pub name: String,
}

pub async fn version() -> Json<VersionResponse> {
    Json(VersionResponse {
        version: env!("CARGO_PKG_VERSION").to_string(),
        name: "MockPilot".to_string(),
    })
}

pub async fn reset_all(
    State(state): State<Arc<AdminState>>,
    Query(query): Query<ResetQuery>,
) -> Result<StatusCode, ApiError> {
    // Guard this destructive endpoint behind an explicit confirmation so a
    // stray or accidental POST can't wipe all data (MP-009). Note this is NOT
    // CSRF protection — a forged cross-site request can include the query
    // param just as easily; configure an admin API key (`require_api_key`)
    // when the admin port is reachable from a browser.
    if !query.confirm {
        tracing::warn!("Rejected POST /reset without ?confirm=true");
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "POST /reset deletes all stubs, contracts, and journal entries, and resets scenario state; \
             pass ?confirm=true to confirm",
        ));
    }
    // Use the existing contract-store interface, and surface failures before
    // changing the mock router or its stubs. This reset is not a transaction.
    let contracts = state
        .storage
        .contracts
        .get_all()
        .await
        .map_err(|_| ApiError::internal())?;
    for contract in contracts {
        state
            .storage
            .contracts
            .delete(&contract.id)
            .await
            .map_err(|_| ApiError::internal())?;
    }

    state
        .storage
        .stubs
        .clear()
        .await
        .map_err(|_| ApiError::internal())?;
    state
        .storage
        .journal
        .clear()
        .await
        .map_err(|_| ApiError::internal())?;
    state
        .storage
        .scenarios
        .reset_all()
        .await
        .map_err(|_| ApiError::internal())?;

    // Clear the remaining protocol stub stores (MP-041). Scenario definitions
    // are retained above, with their current state reset to Started.
    state
        .storage
        .sse_stubs
        .clear()
        .await
        .map_err(|_| ApiError::internal())?;
    state
        .storage
        .websocket_stubs
        .clear()
        .await
        .map_err(|_| ApiError::internal())?;
    state
        .storage
        .graphql_stubs
        .clear()
        .await
        .map_err(|_| ApiError::internal())?;
    state
        .storage
        .grpc_stubs
        .clear()
        .await
        .map_err(|_| ApiError::internal())?;

    // Rebuild router (now empty)
    let mut router: tokio::sync::RwLockWriteGuard<'_, mockpilot_core::matching::StubRouter> =
        state.router.write().await;
    router.rebuild(&[]);

    Ok(StatusCode::OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_health_returns_ok() {
        let Json(response) = health().await;
        assert_eq!(response.status, "ok");
    }

    #[tokio::test]
    async fn test_version_returns_correct_info() {
        let Json(response) = version().await;
        assert_eq!(response.name, "MockPilot");
        assert!(!response.version.is_empty());
        // Version should be a valid semver-like string
        assert!(response.version.contains('.'));
    }

    #[test]
    fn test_health_response_serialization() {
        let response = HealthResponse {
            status: "ok".to_string(),
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["status"], "ok");
    }

    #[test]
    fn test_version_response_serialization() {
        let response = VersionResponse {
            version: "1.0.0".to_string(),
            name: "MockPilot".to_string(),
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["version"], "1.0.0");
        assert_eq!(json["name"], "MockPilot");
    }
}
