use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::recording::RecordingState;
use std::sync::Arc;

use crate::routes::AdminState;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartRecordingRequest {
    pub target_url: String,
    #[serde(default)]
    pub url_filters: Vec<String>,
    #[serde(default)]
    pub sensitive_headers: Vec<String>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopRecordingResponse {
    pub message: String,
    pub interactions_captured: u64,
}

pub async fn start_recording(
    State(state): State<Arc<AdminState>>,
    Json(req): Json<StartRecordingRequest>,
) -> Result<Json<RecordingState>, StatusCode> {
    let mut recording = state.recording_state.write().await;
    if recording.active {
        return Err(StatusCode::CONFLICT);
    }

    let mut new_state = RecordingState::new(&req.target_url);
    new_state.url_filters = req.url_filters;
    *recording = new_state.clone();
    drop(recording);

    // Publish event
    let event = serde_json::json!({
        "type": "recording_started",
        "data": { "target_url": req.target_url }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok(Json(new_state))
}

pub async fn stop_recording(
    State(state): State<Arc<AdminState>>,
) -> Result<Json<StopRecordingResponse>, StatusCode> {
    let mut recording = state.recording_state.write().await;
    if !recording.active {
        return Err(StatusCode::CONFLICT);
    }

    let interactions_captured = recording.interactions_captured;
    *recording = RecordingState::stopped();
    drop(recording);

    // Publish event
    let event = serde_json::json!({
        "type": "recording_stopped",
        "data": { "stubs_generated": interactions_captured }
    });
    let _ = state.event_tx.send(event.to_string());

    Ok(Json(StopRecordingResponse {
        message: "Recording stopped".to_string(),
        interactions_captured,
    }))
}

pub async fn recording_status(
    State(state): State<Arc<AdminState>>,
) -> Result<Json<RecordingState>, StatusCode> {
    let recording = state.recording_state.read().await;
    Ok(Json(recording.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_start_recording_request_deserialization() {
        let json = serde_json::json!({
            "targetUrl": "https://api.example.com",
            "urlFilters": ["/api/v1"],
            "sensitiveHeaders": ["Authorization"]
        });
        let req: StartRecordingRequest = serde_json::from_value(json).unwrap();
        assert_eq!(req.target_url, "https://api.example.com");
        assert_eq!(req.url_filters, vec!["/api/v1"]);
        assert_eq!(req.sensitive_headers, vec!["Authorization"]);
    }

    #[test]
    fn test_start_recording_request_defaults() {
        let json = serde_json::json!({
            "targetUrl": "https://api.example.com"
        });
        let req: StartRecordingRequest = serde_json::from_value(json).unwrap();
        assert_eq!(req.target_url, "https://api.example.com");
        assert!(req.url_filters.is_empty());
        assert!(req.sensitive_headers.is_empty());
    }

    #[test]
    fn test_stop_recording_response_serialization() {
        let response = StopRecordingResponse {
            message: "Recording stopped".to_string(),
            interactions_captured: 10,
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["message"], "Recording stopped");
        assert_eq!(json["interactionsCaptured"], 10);
    }

    #[test]
    fn test_recording_state_inactive_serialization() {
        let state = RecordingState::stopped();
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["active"], false);
        assert_eq!(json["interactionsCaptured"], 0);
    }
}
