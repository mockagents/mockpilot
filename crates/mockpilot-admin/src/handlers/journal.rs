use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::journal::{RecordedRequest, ServeEvent};
use mockpilot_core::matching::request_matcher::{HttpMethod, IncomingRequest};
use mockpilot_core::matching::MatchResult;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use crate::routes::AdminState;

#[derive(serde::Deserialize)]
pub struct JournalQuery {
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

#[derive(serde::Serialize)]
pub struct JournalResponse {
    pub events: Vec<ServeEvent>,
    pub total: u64,
}

/// Upper bound on how many journal entries a single request may return, so a
/// caller can't ask for a huge page and exhaust server memory (MP-044).
const MAX_JOURNAL_LIMIT: u64 = 1_000;

pub async fn get_journal(
    State(state): State<Arc<AdminState>>,
    Query(query): Query<JournalQuery>,
) -> Result<Json<JournalResponse>, StatusCode> {
    let limit = query.limit.unwrap_or(50).min(MAX_JOURNAL_LIMIT);
    let offset = query.offset.unwrap_or(0);

    let events = state
        .storage
        .journal
        .get_recent(limit, offset)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let total = state
        .storage
        .journal
        .count()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(JournalResponse { events, total }))
}

pub async fn get_event(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<ServeEvent>, StatusCode> {
    match state.storage.journal.get(&id).await {
        Ok(Some(event)) => Ok(Json(event)),
        Ok(None) => Err(StatusCode::NOT_FOUND),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

pub async fn clear_journal(State(state): State<Arc<AdminState>>) -> Result<StatusCode, StatusCode> {
    state
        .storage
        .journal
        .clear()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Serialize)]
pub struct CountResponse {
    pub count: u64,
}

pub async fn count_journal(
    State(state): State<Arc<AdminState>>,
) -> Result<Json<CountResponse>, StatusCode> {
    let count = state
        .storage
        .journal
        .count()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(CountResponse { count }))
}

// --- Near-miss debugging ---

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NearMissResponse {
    pub near_misses: Vec<NearMissEntry>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NearMissEntry {
    pub request: RecordedRequest,
    pub closest_stubs: Vec<StubMatchDetail>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StubMatchDetail {
    pub stub_id: Uuid,
    pub stub_name: Option<String>,
    pub distance: f64,
    pub match_result: MatchResult,
}

fn recorded_to_incoming(req: &RecordedRequest) -> IncomingRequest {
    IncomingRequest {
        method: req.method.parse().unwrap_or(HttpMethod::Any),
        url: req.url.clone(),
        headers: req.headers.clone(),
        query_params: req.query_params.clone(),
        cookies: HashMap::new(),
        body: req.body.clone(),
    }
}

/// Near-miss analysis is an interactive debugging aid (scores every analysed
/// request against every stub), not a polling endpoint. `limit` defaults to 20
/// and is capped at 100; `offset` pages through the journal.
pub async fn get_near_misses(
    State(state): State<Arc<AdminState>>,
    Query(query): Query<JournalQuery>,
) -> Result<Json<NearMissResponse>, StatusCode> {
    const MAX_NEAR_MISSES: u64 = 100;
    let limit = query.limit.unwrap_or(20).min(MAX_NEAR_MISSES);
    let offset = query.offset.unwrap_or(0);

    // Over-fetch a bounded window (matched events get filtered out), then keep
    // at most `limit` unmatched events to analyse.
    let window = limit.saturating_mul(5).clamp(50, 500);
    let events = state
        .storage
        .journal
        .get_recent(window, offset)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let unmatched: Vec<&ServeEvent> = events
        .iter()
        .filter(|e| !e.was_matched)
        .take(limit as usize)
        .collect();

    // Nothing to analyse — skip the (potentially large) stub table scan.
    if unmatched.is_empty() {
        return Ok(Json(NearMissResponse {
            near_misses: vec![],
        }));
    }

    // Single stub fetch shared across all analysed events.
    let stubs = state
        .storage
        .stubs
        .get_all()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let mut near_misses = Vec::new();

    for event in unmatched {
        let incoming = recorded_to_incoming(&event.request);

        // Compute match distance against all stubs
        let mut candidates: Vec<StubMatchDetail> = stubs
            .iter()
            .map(|stub| {
                let match_result = stub.request.match_request(&incoming);
                StubMatchDetail {
                    stub_id: stub.id,
                    stub_name: stub.name.clone(),
                    distance: match_result.distance,
                    match_result,
                }
            })
            .collect();

        // Sort by distance ascending (closest first)
        candidates.sort_by(|a, b| {
            a.distance
                .partial_cmp(&b.distance)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Take top 3
        candidates.truncate(3);

        near_misses.push(NearMissEntry {
            request: event.request.clone(),
            closest_stubs: candidates,
        });
    }

    Ok(Json(NearMissResponse { near_misses }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_journal_response_empty_serialization() {
        let response = JournalResponse {
            events: vec![],
            total: 0,
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["total"], 0);
        assert!(json["events"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_count_response_serialization() {
        let response = CountResponse { count: 0 };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["count"], 0);

        let response = CountResponse { count: 42 };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["count"], 42);
    }

    #[test]
    fn test_journal_query_deserialization_defaults() {
        let json = serde_json::json!({});
        let query: JournalQuery = serde_json::from_value(json).unwrap();
        assert!(query.limit.is_none());
        assert!(query.offset.is_none());
    }

    #[test]
    fn test_journal_query_deserialization_with_values() {
        let json = serde_json::json!({"limit": 10, "offset": 5});
        let query: JournalQuery = serde_json::from_value(json).unwrap();
        assert_eq!(query.limit, Some(10));
        assert_eq!(query.offset, Some(5));
    }

    #[test]
    fn test_near_miss_response_serialization() {
        let response = NearMissResponse {
            near_misses: vec![],
        };
        let json = serde_json::to_value(&response).unwrap();
        assert!(json["nearMisses"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_stub_match_detail_serialization() {
        let detail = StubMatchDetail {
            stub_id: Uuid::new_v4(),
            stub_name: Some("Test stub".to_string()),
            distance: 0.5,
            match_result: MatchResult {
                distance: 0.5,
                is_exact: false,
                sub_results: vec![],
                explanation: None,
            },
        };
        let json = serde_json::to_value(&detail).unwrap();
        assert_eq!(json["stubName"], "Test stub");
        assert_eq!(json["distance"], 0.5);
    }
}
