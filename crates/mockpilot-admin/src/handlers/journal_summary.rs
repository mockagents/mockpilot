use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{StatusCode, Uri};
use axum::Json;
use mockpilot_core::journal::{RecordedRequest, RecordedResponse, ServeEvent};
use mockpilot_core::matching::MatchResult;

use super::journal::{get_journal, JournalQuery, JournalResponse};
use crate::routes::AdminState;

/// Return the same bounded, newest-first page as /journal. The dashboard can
/// poll this endpoint and retrieve sensitive details by ID only on inspection.
pub async fn get_summary(
    state: State<Arc<AdminState>>,
    query: Query<JournalQuery>,
) -> Result<Json<JournalResponse>, StatusCode> {
    let Json(mut page) = get_journal(state, query).await?;
    for event in &mut page.events {
        summarize(event);
    }
    Ok(Json(page))
}

fn summarize(event: &mut ServeEvent) {
    // An absolute-form request target can include credentials in the authority.
    // Only retain the parsed path, even for requests without a query string.
    let path = event
        .request
        .url
        .parse::<Uri>()
        .map(|uri| uri.path().to_owned())
        .unwrap_or_default();
    event.request = RecordedRequest {
        method: std::mem::take(&mut event.request.method),
        url: path,
        headers: Default::default(),
        query_params: Default::default(),
        body: None,
    };
    event.response = event.response.as_ref().map(|response| RecordedResponse {
        status: response.status,
        headers: Default::default(),
        body: None,
    });
    // Explanations and nested field results can contain raw request values.
    // Preserve only the fixed markers needed to classify exceptional outcomes.
    event.match_result = match event
        .match_result
        .as_ref()
        .and_then(|m| m.explanation.as_deref())
    {
        Some("Proxied to recording target") => {
            Some(MatchResult::no_match("Proxied to recording target"))
        }
        Some(reason) if reason.starts_with("Response error: ") => {
            Some(MatchResult::exact_with_explanation("Response error"))
        }
        _ => None,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routes::{admin_router, auth_tests::state};
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use serde_json::json;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn request() -> RecordedRequest {
        RecordedRequest {
            method: "POST".into(),
            url: "https://private.example/callbacks/payment?token=private".into(),
            headers: [("authorization".into(), "private".into())].into(),
            query_params: [("token".into(), "private".into())].into(),
            body: Some("private".into()),
        }
    }

    #[tokio::test]
    async fn summary_is_protected_paged_and_leaves_the_full_event_intact() {
        let state = state(Some("test-key"));
        let journal = &state.storage.journal;
        let event = ServeEvent::matched(
            Uuid::new_v4(),
            request(),
            RecordedResponse {
                status: 202,
                headers: [("set-cookie".into(), "private".into())].into(),
                body: Some("private".into()),
            },
            MatchResult::exact_with_explanation("private"),
            14,
        );
        journal.add(&event).await.unwrap();
        journal
            .add(&ServeEvent::unmatched(
                request(),
                MatchResult::no_match("private"),
            ))
            .await
            .unwrap();
        let app = admin_router(state.clone());
        let path = "/journal/summary?limit=1&offset=1";
        let response = app
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let response = app
            .oneshot(
                Request::get(path)
                    .header("x-api-key", "test-key")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            page,
            json!({"total": 2, "events": [{
                "id": event.id, "stubId": event.stub_id, "wasMatched": true,
                "timestamp": event.timestamp, "durationMs": 14,
                "request": {"method": "POST", "url": "/callbacks/payment", "headers": {}, "queryParams": {}},
                "response": {"status": 202, "headers": {}}
            }]})
        );
        let original = journal.get(&event.id).await.unwrap().unwrap();
        assert_eq!(original.request.url, event.request.url);
        assert_eq!(original.response.unwrap().body.as_deref(), Some("private"));
    }

    #[test]
    fn summary_preserves_nulls_and_only_exposes_known_markers() {
        for (reason, expected) in [
            (
                "Proxied to recording target",
                Some("Proxied to recording target"),
            ),
            ("Proxied to recording target private", None),
            ("Response error: private", Some("Response error")),
            ("Mismatch on field: private", None),
        ] {
            let mut event = ServeEvent::unmatched(request(), MatchResult::no_match(reason));
            summarize(&mut event);
            assert!(
                event.response.is_none() && event.duration_ms.is_none() && event.stub_id.is_none()
            );
            assert!(!event.was_matched);
            assert_eq!(
                event
                    .match_result
                    .as_ref()
                    .and_then(|m| m.explanation.as_deref()),
                expected
            );
            assert!(!serde_json::to_string(&event).unwrap().contains("private"));
        }
    }
}
