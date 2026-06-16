use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::matching::MatchResult;

/// Records an actual request/response pair for verification and debugging.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServeEvent {
    pub id: Uuid,
    pub stub_id: Option<Uuid>,
    pub request: RecordedRequest,
    pub response: Option<RecordedResponse>,
    pub was_matched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub match_result: Option<MatchResult>,
    pub timestamp: DateTime<Utc>,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedRequest {
    pub method: String,
    pub url: String,
    pub headers: HashMap<String, String>,
    pub query_params: HashMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

impl ServeEvent {
    pub fn matched(
        stub_id: Uuid,
        request: RecordedRequest,
        response: RecordedResponse,
        match_result: MatchResult,
        duration_ms: u64,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            stub_id: Some(stub_id),
            request,
            response: Some(response),
            was_matched: true,
            match_result: Some(match_result),
            timestamp: Utc::now(),
            duration_ms: Some(duration_ms),
        }
    }

    pub fn unmatched(request: RecordedRequest, match_result: MatchResult) -> Self {
        Self {
            id: Uuid::new_v4(),
            stub_id: None,
            request,
            response: None,
            was_matched: false,
            match_result: Some(match_result),
            timestamp: Utc::now(),
            duration_ms: None,
        }
    }
}
