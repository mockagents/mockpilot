use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use mockpilot_core::recording::RecordingState;
use std::net::IpAddr;
use std::sync::Arc;

use crate::routes::AdminState;

/// Validate a recording proxy target URL to prevent SSRF.
///
/// The recording proxy forwards every unmatched request to `target_url`, so an
/// unvalidated value would let a caller reach internal services (cloud metadata
/// at `169.254.169.254`, `localhost`, private subnets). We require an http(s)
/// URL with a host and reject loopback / link-local / private / unspecified
/// destinations.
fn validate_target_url(raw: &str) -> Result<(), StatusCode> {
    let parsed = url::Url::parse(raw).map_err(|_| StatusCode::BAD_REQUEST)?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(StatusCode::BAD_REQUEST);
    }

    match parsed.host() {
        Some(url::Host::Domain(domain)) => {
            if domain.eq_ignore_ascii_case("localhost") {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
        Some(url::Host::Ipv4(ip)) => {
            if is_blocked_ip(IpAddr::V4(ip)) {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
        Some(url::Host::Ipv6(ip)) => {
            if is_blocked_ip(IpAddr::V6(ip)) {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
        None => return Err(StatusCode::BAD_REQUEST),
    }

    Ok(())
}

/// Internal / non-routable addresses that must never be proxied to.
fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback() || v6.is_unspecified() {
                return true;
            }
            // IPv4-mapped (e.g. ::ffff:127.0.0.1) — apply the IPv4 rules so the
            // v4 internal ranges can't be reached through a v6 literal.
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_blocked_ip(IpAddr::V4(v4));
            }
            let seg0 = v6.segments()[0];
            (seg0 & 0xfe00) == 0xfc00      // unique local fc00::/7
                || (seg0 & 0xffc0) == 0xfe80 // link-local fe80::/10
        }
    }
}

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
    // Reject SSRF-prone targets before touching any state.
    validate_target_url(&req.target_url)?;

    let mut recording = state.recording_state.write().await;
    if recording.active {
        return Err(StatusCode::CONFLICT);
    }

    let mut new_state = RecordingState::new(&req.target_url);
    new_state.url_filters = req.url_filters;
    *recording = new_state.clone();
    drop(recording);

    // Apply caller-supplied redaction headers for this session so they don't
    // get written verbatim into recorded stubs.
    {
        let mut processor = state.recording_processor.write().await;
        processor.reset();
        processor.clear_session_sensitive_headers();
        for header in &req.sensitive_headers {
            processor.add_sensitive_header(header);
        }
    }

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

    // Drop caller-supplied session redaction headers so they don't leak into a
    // later recording session that didn't request them.
    state
        .recording_processor
        .write()
        .await
        .clear_session_sensitive_headers();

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
    fn test_validate_target_url_accepts_public_https() {
        assert!(validate_target_url("https://api.example.com").is_ok());
        assert!(validate_target_url("http://example.com:8080/path").is_ok());
        assert!(validate_target_url("https://93.184.216.34").is_ok());
    }

    #[test]
    fn test_validate_target_url_rejects_non_http_schemes() {
        assert!(validate_target_url("file:///etc/passwd").is_err());
        assert!(validate_target_url("ftp://example.com").is_err());
        assert!(validate_target_url("not a url").is_err());
    }

    #[test]
    fn test_validate_target_url_rejects_internal_targets() {
        // Cloud metadata endpoint (link-local)
        assert!(validate_target_url("http://169.254.169.254/").is_err());
        // Loopback and localhost
        assert!(validate_target_url("http://127.0.0.1:22/").is_err());
        assert!(validate_target_url("http://localhost/").is_err());
        assert!(validate_target_url("http://[::1]/").is_err());
        // Private ranges
        assert!(validate_target_url("http://10.0.0.5/").is_err());
        assert!(validate_target_url("http://192.168.1.1/").is_err());
        assert!(validate_target_url("http://0.0.0.0/").is_err());
        // IPv6 internal ranges and IPv4-mapped forms
        assert!(validate_target_url("http://[fe80::1]/").is_err()); // link-local
        assert!(validate_target_url("http://[fc00::1]/").is_err()); // unique-local
        assert!(validate_target_url("http://[::ffff:127.0.0.1]/").is_err()); // mapped loopback
        assert!(validate_target_url("http://[::ffff:10.0.0.1]/").is_err()); // mapped private
    }

    #[test]
    fn test_recording_state_inactive_serialization() {
        let state = RecordingState::stopped();
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["active"], false);
        assert_eq!(json["interactionsCaptured"], 0);
    }
}
