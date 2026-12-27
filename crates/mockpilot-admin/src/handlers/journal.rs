use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::journal::{RecordedRequest, ServeEvent};
use mockpilot_core::matching::request_matcher::{HttpMethod, IncomingRequest};
use mockpilot_core::matching::MatchResult;
use mockpilot_core::stub::StubMapping;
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
pub struct EventNearMissResponse {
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
    // HTTP joins repeated Cookie headers with ", " when recording them.
    let cookies = req
        .headers
        .get("cookie")
        .into_iter()
        .flat_map(|value| value.split(", "))
        .flat_map(|header| header.split("; "))
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    IncomingRequest {
        method: req.method.parse().unwrap_or(HttpMethod::Any),
        url: req.url.clone(),
        headers: req.headers.clone(),
        query_params: req.query_params.clone(),
        cookies,
        body: req.body.clone(),
    }
}

fn closest_stubs(request: &RecordedRequest, stubs: &[StubMapping]) -> Vec<StubMatchDetail> {
    let incoming = recorded_to_incoming(request);
    let mut candidates = Vec::with_capacity(4);
    let path = request.url.split('?').next().unwrap_or_default();
    for stub in stubs {
        let match_result = stub.request.match_request(&incoming);
        // When two required fields both score a full mismatch, prefer
        // a route with more leading path segments in common. Keep the
        // engine's numeric distance and the actual routing order unchanged.
        let shared_segments = stub.request.url.static_path().map_or(0, |pattern| {
            path.split('/')
                .zip(pattern.split('/'))
                .take_while(|(actual, expected)| actual == expected)
                .count()
        });
        candidates.push((
            shared_segments,
            StubMatchDetail {
                stub_id: stub.id,
                stub_name: stub.name.clone(),
                distance: match_result.distance,
                match_result,
            },
        ));
        // A required field mismatch saturates distance at 1. Break ties in
        // favour of the same route, then by ID for stable results on refresh.
        let route_mismatches = |detail: &StubMatchDetail| {
            detail
                .match_result
                .sub_results
                .iter()
                .filter(|part| {
                    matches!(part.field_name.as_str(), "method" | "url") && !part.result.is_exact
                })
                .count()
        };
        candidates.sort_unstable_by(|(segments_a, a), (segments_b, b)| {
            a.distance
                .total_cmp(&b.distance)
                .then_with(|| route_mismatches(a).cmp(&route_mismatches(b)))
                .then_with(|| segments_b.cmp(segments_a))
                .then_with(|| a.stub_id.cmp(&b.stub_id))
        });
        candidates.truncate(3);
    }
    candidates.into_iter().map(|(_, detail)| detail).collect()
}

/// Re-evaluate one recorded request against today's HTTP patterns. Looking up
/// the event by ID prevents new traffic from shifting a paginated selection.
pub async fn get_event_near_misses(
    State(state): State<Arc<AdminState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<EventNearMissResponse>, StatusCode> {
    let Json(event) = get_event(State(state.clone()), Path(id)).await?;
    let closest_stubs = if event.was_matched || event.request.method == "WEBSOCKET" {
        Vec::new()
    } else {
        let stubs = state
            .storage
            .stubs
            .get_all()
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        closest_stubs(&event.request, &stubs)
    };
    Ok(Json(EventNearMissResponse { closest_stubs }))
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

    let near_misses = unmatched
        .into_iter()
        .map(|event| NearMissEntry {
            request: event.request.clone(),
            closest_stubs: closest_stubs(&event.request, &stubs),
        })
        .collect();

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
