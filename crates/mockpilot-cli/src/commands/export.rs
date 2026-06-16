use anyhow::{Context, Result};
use mockpilot_core::stub::StubMapping;

pub async fn run(output: &str) -> Result<()> {
    run_with_port(output, 8081).await
}

pub async fn run_with_port(output: &str, admin_port: u16) -> Result<()> {
    tracing::info!("Exporting stubs to: {}", output);

    let url = format!("http://localhost:{}/stubs", admin_port);
    let client = reqwest::Client::new();

    let resp = client
        .get(&url)
        .send()
        .await
        .context("Failed to connect to admin API. Is the server running?")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        anyhow::bail!("Admin API returned {}: {}", status, body);
    }

    #[derive(serde::Deserialize)]
    struct StubListResponse {
        stubs: Vec<StubMapping>,
        #[allow(dead_code)]
        total: u64,
    }

    let response: StubListResponse = resp.json().await.context("Failed to parse response")?;
    let stubs = response.stubs;
    let count = stubs.len();

    let json = serde_json::to_string_pretty(&stubs).context("Failed to serialize stubs")?;
    std::fs::write(output, json).context(format!("Failed to write to {}", output))?;

    println!("Exported {} stubs to {}", count, output);
    Ok(())
}

#[cfg(test)]
mod tests {
    use mockpilot_core::stub::StubMapping;

    fn stub_json(method: &str, url_path: &str, status: u16) -> String {
        let id = uuid::Uuid::new_v4();
        format!(
            r#"{{
                "id": "{}",
                "request": {{
                    "method": "{}",
                    "url": {{ "type": "Url", "value": "{}" }}
                }},
                "response": {{
                    "status": {}
                }}
            }}"#,
            id, method, url_path, status
        )
    }

    #[test]
    fn test_serialize_stubs_to_json() {
        let json = stub_json("GET", "/api/test", 200);
        let stub: StubMapping = serde_json::from_str(&json).unwrap();
        let serialized = serde_json::to_string_pretty(&vec![stub]).unwrap();
        assert!(serialized.contains("/api/test"));
        assert!(serialized.contains("200"));
    }

    #[test]
    fn test_serialize_empty_stub_list() {
        let stubs: Vec<StubMapping> = vec![];
        let serialized = serde_json::to_string_pretty(&stubs).unwrap();
        assert_eq!(serialized, "[]");
    }

    #[test]
    fn test_roundtrip_serialization() {
        let json = stub_json("POST", "/api/data", 201);
        let stub: StubMapping = serde_json::from_str(&json).unwrap();
        let serialized = serde_json::to_string(&stub).unwrap();
        let deserialized: StubMapping = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized.response.status, 201);
        assert_eq!(stub.id, deserialized.id);
    }

    #[test]
    fn test_serialize_multiple_stubs() {
        let json = format!("[{}, {}]", stub_json("GET", "/a", 200), stub_json("DELETE", "/b", 204));
        let stubs: Vec<StubMapping> = serde_json::from_str(&json).unwrap();
        let serialized = serde_json::to_string_pretty(&stubs).unwrap();
        let deserialized: Vec<StubMapping> = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized.len(), 2);
        assert_eq!(deserialized[0].response.status, 200);
        assert_eq!(deserialized[1].response.status, 204);
    }

    #[test]
    fn test_serialize_preserves_name_and_priority() {
        let id = uuid::Uuid::new_v4();
        let json = format!(r#"{{
            "id": "{}",
            "name": "test stub",
            "priority": 3,
            "request": {{ "method": "GET", "url": {{ "type": "Url", "value": "/named" }} }},
            "response": {{ "status": 200 }}
        }}"#, id);
        let json = json.as_str();
        let stub: StubMapping = serde_json::from_str(json).unwrap();
        let serialized = serde_json::to_string(&stub).unwrap();
        assert!(serialized.contains("test stub"));
        assert!(serialized.contains("\"priority\":3"));
    }
}
