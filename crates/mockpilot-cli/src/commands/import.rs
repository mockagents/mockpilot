use anyhow::{Context, Result};
use mockpilot_core::stub::StubMapping;
use std::path::Path;

pub async fn run(path: &str, connection: &super::connection::AdminConnection) -> Result<()> {
    tracing::info!("Importing stubs from: {}", path);

    let dir = Path::new(path);
    if !dir.exists() {
        anyhow::bail!("Path does not exist: {}", path);
    }

    let mut all_stubs: Vec<StubMapping> = Vec::new();
    let mut file_count = 0u64;

    let entries: Vec<_> = if dir.is_file() {
        vec![dir.to_path_buf()]
    } else {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir).context("Failed to read directory")? {
            let entry = entry?;
            let path = entry.path();
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if matches!(ext, "json" | "yaml" | "yml") {
                    files.push(path);
                }
            }
        }
        files.sort();
        files
    };

    for file_path in &entries {
        let content = std::fs::read_to_string(file_path)
            .context(format!("Failed to read {:?}", file_path))?;
        let ext = file_path.extension().and_then(|e| e.to_str()).unwrap_or("");

        let stubs: Vec<StubMapping> = match ext {
            "json" => {
                // Try as array first, then as single stub
                if let Ok(arr) = serde_json::from_str::<Vec<StubMapping>>(&content) {
                    arr
                } else {
                    let stub: StubMapping = serde_json::from_str(&content)
                        .context(format!("Failed to parse {:?}", file_path))?;
                    vec![stub]
                }
            }
            "yaml" | "yml" => {
                if let Ok(arr) = serde_yaml::from_str::<Vec<StubMapping>>(&content) {
                    arr
                } else {
                    let stub: StubMapping = serde_yaml::from_str(&content)
                        .context(format!("Failed to parse {:?}", file_path))?;
                    vec![stub]
                }
            }
            _ => continue,
        };

        all_stubs.extend(stubs);
        file_count += 1;
    }

    if all_stubs.is_empty() {
        println!("No stubs found in {}", path);
        return Ok(());
    }

    // POST to admin API

    #[derive(serde::Serialize)]
    struct BatchRequest {
        stubs: Vec<StubMapping>,
    }

    let stub_count = all_stubs.len();
    let resp = connection
        .request(reqwest::Method::POST, "/stubs/batch")?
        .json(&BatchRequest { stubs: all_stubs })
        .send()
        .await
        .context("Failed to connect to admin API. Is the server running?")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        anyhow::bail!("Admin API returned {}: {}", status, body);
    }

    println!("Imported {} stubs from {} files", stub_count, file_count);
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
    fn test_parse_single_stub_json() {
        let json = stub_json("GET", "/api/test", 200);
        let stub: StubMapping = serde_json::from_str(&json).unwrap();
        assert_eq!(stub.response.status, 200);
    }

    #[test]
    fn test_parse_stub_array_json() {
        let json = format!(
            "[{}, {}]",
            stub_json("GET", "/api/one", 200),
            stub_json("POST", "/api/two", 201)
        );
        let stubs: Vec<StubMapping> = serde_json::from_str(&json).unwrap();
        assert_eq!(stubs.len(), 2);
        assert_eq!(stubs[0].response.status, 200);
        assert_eq!(stubs[1].response.status, 201);
    }

    #[test]
    fn test_parse_malformed_json_fails() {
        let bad_json = r#"{ not valid json }"#;
        let result = serde_json::from_str::<StubMapping>(bad_json);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_missing_required_fields_fails() {
        // Missing "request" field
        let json = r#"{ "response": { "status": 200 } }"#;
        let result = serde_json::from_str::<StubMapping>(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_stub_with_name_and_priority() {
        let id = uuid::Uuid::new_v4();
        let json = format!(
            r#"{{
            "id": "{}",
            "name": "my stub",
            "priority": 10,
            "request": {{ "method": "GET", "url": {{ "type": "Url", "value": "/test" }} }},
            "response": {{ "status": 204 }}
        }}"#,
            id
        );
        let json = json.as_str();
        let stub: StubMapping = serde_json::from_str(json).unwrap();
        assert_eq!(stub.name, Some("my stub".to_string()));
        assert_eq!(stub.priority, 10);
        assert_eq!(stub.response.status, 204);
    }

    #[test]
    fn test_parse_yaml_single_stub() {
        let id = uuid::Uuid::new_v4();
        let yaml = format!(
            r#"
id: "{}"
request:
  method: GET
  url:
    type: Url
    value: /api/yaml
response:
  status: 200
"#,
            id
        );
        let stub: StubMapping = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(stub.response.status, 200);
    }

    #[test]
    fn test_parse_yaml_stub_array() {
        let id1 = uuid::Uuid::new_v4();
        let id2 = uuid::Uuid::new_v4();
        let yaml = format!(
            r#"
- id: "{}"
  request:
    method: GET
    url:
      type: Url
      value: /one
  response:
    status: 200
- id: "{}"
  request:
    method: POST
    url:
      type: Url
      value: /two
  response:
    status: 201
"#,
            id1, id2
        );
        let stubs: Vec<StubMapping> = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(stubs.len(), 2);
    }

    #[test]
    fn test_parse_malformed_yaml_fails() {
        let bad_yaml = ":::invalid\n  yaml: [";
        let result = serde_yaml::from_str::<StubMapping>(bad_yaml);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_empty_array_json() {
        let json = "[]";
        let stubs: Vec<StubMapping> = serde_json::from_str(json).unwrap();
        assert!(stubs.is_empty());
    }
}
