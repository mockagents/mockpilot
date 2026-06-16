use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::scenario::Scenario;
use std::sync::Arc;

use crate::routes::AdminState;

#[derive(serde::Serialize)]
pub struct ScenarioListResponse {
    pub scenarios: Vec<Scenario>,
}

pub async fn list_scenarios(
    State(state): State<Arc<AdminState>>,
) -> Result<Json<ScenarioListResponse>, StatusCode> {
    let scenarios = state
        .storage
        .scenarios
        .get_all()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(ScenarioListResponse { scenarios }))
}

pub async fn reset_scenario(
    State(state): State<Arc<AdminState>>,
    Path(name): Path<String>,
) -> Result<StatusCode, StatusCode> {
    state
        .storage
        .scenarios
        .reset(&name)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::OK)
}

pub async fn reset_all_scenarios(
    State(state): State<Arc<AdminState>>,
) -> Result<StatusCode, StatusCode> {
    state
        .storage
        .scenarios
        .reset_all()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scenario_list_response_empty_serialization() {
        let response = ScenarioListResponse {
            scenarios: vec![],
        };
        let json = serde_json::to_value(&response).unwrap();
        assert!(json["scenarios"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_scenario_list_response_with_scenarios() {
        let scenario = Scenario {
            name: "checkout-flow".to_string(),
            namespace: None,
            current_state: "Started".to_string(),
            states: vec![],
            transitions: vec![],
            timeout: None,
            created_at: chrono::Utc::now(),
            last_transition_at: None,
        };
        let response = ScenarioListResponse {
            scenarios: vec![scenario],
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["scenarios"].as_array().unwrap().len(), 1);
        assert_eq!(json["scenarios"][0]["name"], "checkout-flow");
        assert_eq!(json["scenarios"][0]["currentState"], "Started");
    }
}
