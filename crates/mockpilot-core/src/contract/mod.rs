use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::journal::{RecordedRequest, RecordedResponse};
use crate::matching::{HttpMethod, UrlPattern};
use crate::stub::StubMapping;

/// A contract captures expected interactions between a consumer and provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contract {
    pub id: Uuid,
    pub name: String,
    pub interactions: Vec<ContractInteraction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// A single recorded interaction within a contract.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractInteraction {
    pub request: RecordedRequest,
    pub response: RecordedResponse,
    pub recorded_at: DateTime<Utc>,
}

/// Report produced by validating a contract against the current stubs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriftReport {
    pub contract_id: Uuid,
    pub status: DriftStatus,
    pub drifts: Vec<Drift>,
    pub checked_at: DateTime<Utc>,
}

/// Overall severity of detected drift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DriftStatus {
    NoDrift,
    MinorDrift,
    MajorDrift,
    Broken,
}

/// A single detected drift between contract expectation and stub.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Drift {
    pub drift_type: DriftType,
    pub path: String,
    pub expected: String,
    pub actual: String,
    pub description: String,
}

/// Classification of drift type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DriftType {
    StatusCodeChanged,
    HeaderMissing,
    HeaderValueChanged,
    BodyFieldMissing,
    BodyFieldTypeChanged,
    BodyFieldValueChanged,
    EndpointNotMocked,
    ExtraFieldInMock,
}

/// Validates contracts against the current set of stubs.
pub struct ContractValidator;

impl ContractValidator {
    /// Validate a contract against a set of stub mappings, returning a drift report.
    pub fn validate(contract: &Contract, stubs: &[StubMapping]) -> DriftReport {
        let mut drifts = Vec::new();

        for interaction in &contract.interactions {
            match find_matching_stub(&interaction.request, stubs) {
                Some(stub) => {
                    // Compare status codes
                    if interaction.response.status != stub.response.status {
                        drifts.push(Drift {
                            drift_type: DriftType::StatusCodeChanged,
                            path: "$.status".to_string(),
                            expected: interaction.response.status.to_string(),
                            actual: stub.response.status.to_string(),
                            description: format!(
                                "Status code changed from {} to {} for {} {}",
                                interaction.response.status,
                                stub.response.status,
                                interaction.request.method,
                                interaction.request.url
                            ),
                        });
                    }

                    // Compare headers
                    for (name, expected_value) in &interaction.response.headers {
                        match stub.response.headers.get(name) {
                            None => {
                                drifts.push(Drift {
                                    drift_type: DriftType::HeaderMissing,
                                    path: format!("$.headers.{}", name),
                                    expected: expected_value.clone(),
                                    actual: String::new(),
                                    description: format!(
                                        "Header '{}' missing from stub response for {} {}",
                                        name,
                                        interaction.request.method,
                                        interaction.request.url
                                    ),
                                });
                            }
                            Some(actual_values) => {
                                let actual_joined = actual_values.join(", ");
                                if actual_joined != *expected_value {
                                    drifts.push(Drift {
                                        drift_type: DriftType::HeaderValueChanged,
                                        path: format!("$.headers.{}", name),
                                        expected: expected_value.clone(),
                                        actual: actual_joined,
                                        description: format!(
                                            "Header '{}' value changed for {} {}",
                                            name,
                                            interaction.request.method,
                                            interaction.request.url
                                        ),
                                    });
                                }
                            }
                        }
                    }

                    // Compare response bodies (deep JSON comparison)
                    let expected_body = interaction
                        .response
                        .body
                        .as_deref()
                        .and_then(|b| serde_json::from_str::<Value>(b).ok());
                    let actual_body = extract_stub_body_json(&stub.response.body);

                    if let (Some(expected), Some(actual)) = (&expected_body, &actual_body) {
                        compare_json(expected, actual, "$".to_string(), &mut drifts);
                        // Check for extra fields in the stub that aren't in the contract
                        find_extra_fields(expected, actual, "$".to_string(), &mut drifts);
                    }
                }
                None => {
                    drifts.push(Drift {
                        drift_type: DriftType::EndpointNotMocked,
                        path: format!(
                            "{} {}",
                            interaction.request.method, interaction.request.url
                        ),
                        expected: format!(
                            "{} {}",
                            interaction.request.method, interaction.request.url
                        ),
                        actual: String::new(),
                        description: format!(
                            "No stub found matching {} {}",
                            interaction.request.method, interaction.request.url
                        ),
                    });
                }
            }
        }

        let status = compute_drift_status(&drifts);

        DriftReport {
            contract_id: contract.id,
            status,
            drifts,
            checked_at: Utc::now(),
        }
    }
}

/// Find a stub that matches the interaction's request by URL path and method.
fn find_matching_stub<'a>(
    request: &RecordedRequest,
    stubs: &'a [StubMapping],
) -> Option<&'a StubMapping> {
    let req_method = request.method.parse().unwrap_or(HttpMethod::Any);
    let req_path = request.url.split('?').next().unwrap_or(&request.url);

    stubs.iter().find(|stub| {
        // Check method
        let method_matches = match &stub.request.method {
            Some(m) => *m == HttpMethod::Any || *m == req_method,
            None => true,
        };

        if !method_matches {
            return false;
        }

        // Check URL
        match &stub.request.url {
            UrlPattern::Url(url) => url.split('?').next().unwrap_or(url) == req_path,
            UrlPattern::UrlPath(path) => path == req_path,
            UrlPattern::UrlPathTemplate(template) => {
                let template_parts: Vec<&str> = template.split('/').collect();
                let path_parts: Vec<&str> = req_path.split('/').collect();
                if template_parts.len() != path_parts.len() {
                    return false;
                }
                template_parts
                    .iter()
                    .zip(path_parts.iter())
                    .all(|(t, p)| (t.starts_with('{') && t.ends_with('}')) || t == p)
            }
            UrlPattern::UrlRegex(re) => regex::Regex::new(re)
                .map(|r| r.is_match(&request.url))
                .unwrap_or(false),
            UrlPattern::UrlPathRegex(re) => regex::Regex::new(re)
                .map(|r| r.is_match(req_path))
                .unwrap_or(false),
            UrlPattern::Any => true,
        }
    })
}

/// Extract JSON body from a stub's ResponseBody.
fn extract_stub_body_json(
    body: &Option<crate::stub::ResponseBody>,
) -> Option<Value> {
    match body {
        Some(crate::stub::ResponseBody::Json(v)) => Some(v.clone()),
        Some(crate::stub::ResponseBody::Literal(s)) | Some(crate::stub::ResponseBody::Template(s)) => {
            serde_json::from_str(s).ok()
        }
        _ => None,
    }
}

/// Deep-compare two JSON values, tracking the JSON path and recording drifts.
fn compare_json(expected: &Value, actual: &Value, path: String, drifts: &mut Vec<Drift>) {
    match (expected, actual) {
        (Value::Object(exp_map), Value::Object(act_map)) => {
            for (key, exp_val) in exp_map {
                let child_path = format!("{}.{}", path, key);
                match act_map.get(key) {
                    None => {
                        drifts.push(Drift {
                            drift_type: DriftType::BodyFieldMissing,
                            path: child_path,
                            expected: exp_val.to_string(),
                            actual: String::new(),
                            description: format!("Field '{}' missing from stub response body", key),
                        });
                    }
                    Some(act_val) => {
                        compare_json(exp_val, act_val, child_path, drifts);
                    }
                }
            }
        }
        (Value::Array(exp_arr), Value::Array(act_arr)) => {
            for (i, exp_val) in exp_arr.iter().enumerate() {
                let child_path = format!("{}[{}]", path, i);
                match act_arr.get(i) {
                    None => {
                        drifts.push(Drift {
                            drift_type: DriftType::BodyFieldMissing,
                            path: child_path,
                            expected: exp_val.to_string(),
                            actual: String::new(),
                            description: format!("Array element [{}] missing from stub response", i),
                        });
                    }
                    Some(act_val) => {
                        compare_json(exp_val, act_val, child_path, drifts);
                    }
                }
            }
        }
        _ => {
            // Check type mismatch
            if json_type_name(expected) != json_type_name(actual) {
                drifts.push(Drift {
                    drift_type: DriftType::BodyFieldTypeChanged,
                    path: path.clone(),
                    expected: json_type_name(expected).to_string(),
                    actual: json_type_name(actual).to_string(),
                    description: format!(
                        "Type changed from {} to {} at {}",
                        json_type_name(expected),
                        json_type_name(actual),
                        path
                    ),
                });
            } else if expected != actual {
                drifts.push(Drift {
                    drift_type: DriftType::BodyFieldValueChanged,
                    path: path.clone(),
                    expected: expected.to_string(),
                    actual: actual.to_string(),
                    description: format!("Value changed at {}", path),
                });
            }
        }
    }
}

/// Find fields in actual that are not in expected (extra fields in mock).
fn find_extra_fields(expected: &Value, actual: &Value, path: String, drifts: &mut Vec<Drift>) {
    match (expected, actual) {
        (Value::Object(exp_map), Value::Object(act_map)) => {
            for (key, act_val) in act_map {
                let child_path = format!("{}.{}", path, key);
                match exp_map.get(key) {
                    None => {
                        drifts.push(Drift {
                            drift_type: DriftType::ExtraFieldInMock,
                            path: child_path,
                            expected: String::new(),
                            actual: act_val.to_string(),
                            description: format!(
                                "Extra field '{}' in stub response not present in contract",
                                key
                            ),
                        });
                    }
                    Some(exp_val) => {
                        find_extra_fields(exp_val, act_val, child_path, drifts);
                    }
                }
            }
        }
        (Value::Array(exp_arr), Value::Array(act_arr)) => {
            for (i, act_val) in act_arr.iter().enumerate() {
                let child_path = format!("{}[{}]", path, i);
                if let Some(exp_val) = exp_arr.get(i) {
                    find_extra_fields(exp_val, act_val, child_path, drifts);
                }
            }
        }
        _ => {}
    }
}

/// Return a human-readable type name for a JSON value.
fn json_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Compute the overall drift status from a list of drifts.
fn compute_drift_status(drifts: &[Drift]) -> DriftStatus {
    if drifts.is_empty() {
        return DriftStatus::NoDrift;
    }

    let has_broken = drifts
        .iter()
        .any(|d| d.drift_type == DriftType::EndpointNotMocked);
    if has_broken {
        return DriftStatus::Broken;
    }

    let has_major = drifts.iter().any(|d| {
        matches!(
            d.drift_type,
            DriftType::StatusCodeChanged | DriftType::BodyFieldMissing
        )
    });
    if has_major {
        return DriftStatus::MajorDrift;
    }

    let has_minor = drifts.iter().any(|d| {
        matches!(d.drift_type, DriftType::BodyFieldTypeChanged)
    });
    if has_minor {
        return DriftStatus::MinorDrift;
    }

    // Other drifts (value changed, header changed, extra fields) are minor
    DriftStatus::MinorDrift
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matching::RequestPattern;
    use crate::stub::{ResponseBody, ResponseDefinition};
    use std::collections::HashMap;

    fn make_contract_interaction(
        method: &str,
        url: &str,
        status: u16,
        body: Option<&str>,
    ) -> ContractInteraction {
        ContractInteraction {
            request: RecordedRequest {
                method: method.to_string(),
                url: url.to_string(),
                headers: HashMap::new(),
                query_params: HashMap::new(),
                body: None,
            },
            response: RecordedResponse {
                status,
                headers: HashMap::new(),
                body: body.map(|s| s.to_string()),
            },
            recorded_at: Utc::now(),
        }
    }

    fn make_stub(
        method: HttpMethod,
        url: &str,
        status: u16,
        body: Option<Value>,
    ) -> StubMapping {
        let request = RequestPattern {
            method: Some(method),
            url: UrlPattern::UrlPath(url.to_string()),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        };

        let response = ResponseDefinition {
            status,
            body: body.map(ResponseBody::Json),
            ..Default::default()
        };

        StubMapping::new(request, response)
    }

    #[test]
    fn test_no_drift() {
        let contract = Contract {
            id: Uuid::new_v4(),
            name: "test-contract".to_string(),
            interactions: vec![make_contract_interaction(
                "GET",
                "/api/users",
                200,
                Some(r#"{"name":"John","age":30}"#),
            )],
            source_url: None,
            created_at: Utc::now(),
        };

        let stubs = vec![make_stub(
            HttpMethod::Get,
            "/api/users",
            200,
            Some(serde_json::json!({"name": "John", "age": 30})),
        )];

        let report = ContractValidator::validate(&contract, &stubs);
        assert_eq!(report.status, DriftStatus::NoDrift);
        assert!(report.drifts.is_empty());
    }

    #[test]
    fn test_status_code_drift() {
        let contract = Contract {
            id: Uuid::new_v4(),
            name: "test-contract".to_string(),
            interactions: vec![make_contract_interaction("GET", "/api/users", 200, None)],
            source_url: None,
            created_at: Utc::now(),
        };

        let stubs = vec![make_stub(HttpMethod::Get, "/api/users", 404, None)];

        let report = ContractValidator::validate(&contract, &stubs);
        assert_eq!(report.status, DriftStatus::MajorDrift);
        assert_eq!(report.drifts.len(), 1);
        assert_eq!(report.drifts[0].drift_type, DriftType::StatusCodeChanged);
    }

    #[test]
    fn test_body_field_missing() {
        let contract = Contract {
            id: Uuid::new_v4(),
            name: "test-contract".to_string(),
            interactions: vec![make_contract_interaction(
                "GET",
                "/api/users",
                200,
                Some(r#"{"name":"John","email":"john@example.com"}"#),
            )],
            source_url: None,
            created_at: Utc::now(),
        };

        let stubs = vec![make_stub(
            HttpMethod::Get,
            "/api/users",
            200,
            Some(serde_json::json!({"name": "John"})),
        )];

        let report = ContractValidator::validate(&contract, &stubs);
        assert_eq!(report.status, DriftStatus::MajorDrift);
        let missing = report
            .drifts
            .iter()
            .find(|d| d.drift_type == DriftType::BodyFieldMissing)
            .expect("should have BodyFieldMissing drift");
        assert_eq!(missing.path, "$.email");
    }

    #[test]
    fn test_body_field_type_changed() {
        let contract = Contract {
            id: Uuid::new_v4(),
            name: "test-contract".to_string(),
            interactions: vec![make_contract_interaction(
                "GET",
                "/api/users",
                200,
                Some(r#"{"age":30}"#),
            )],
            source_url: None,
            created_at: Utc::now(),
        };

        let stubs = vec![make_stub(
            HttpMethod::Get,
            "/api/users",
            200,
            Some(serde_json::json!({"age": "thirty"})),
        )];

        let report = ContractValidator::validate(&contract, &stubs);
        assert_eq!(report.status, DriftStatus::MinorDrift);
        let type_changed = report
            .drifts
            .iter()
            .find(|d| d.drift_type == DriftType::BodyFieldTypeChanged)
            .expect("should have BodyFieldTypeChanged drift");
        assert_eq!(type_changed.path, "$.age");
    }

    #[test]
    fn test_endpoint_not_mocked() {
        let contract = Contract {
            id: Uuid::new_v4(),
            name: "test-contract".to_string(),
            interactions: vec![make_contract_interaction("GET", "/api/orders", 200, None)],
            source_url: None,
            created_at: Utc::now(),
        };

        let stubs: Vec<StubMapping> = vec![];

        let report = ContractValidator::validate(&contract, &stubs);
        assert_eq!(report.status, DriftStatus::Broken);
        assert_eq!(report.drifts.len(), 1);
        assert_eq!(report.drifts[0].drift_type, DriftType::EndpointNotMocked);
    }

    #[test]
    fn test_full_report_multiple_drifts() {
        let contract = Contract {
            id: Uuid::new_v4(),
            name: "multi-drift-contract".to_string(),
            interactions: vec![
                // Interaction 1: status code changed
                make_contract_interaction("GET", "/api/users", 200, Some(r#"{"name":"John"}"#)),
                // Interaction 2: endpoint not mocked
                make_contract_interaction("POST", "/api/orders", 201, None),
                // Interaction 3: body field type changed
                make_contract_interaction(
                    "GET",
                    "/api/products",
                    200,
                    Some(r#"{"price":19.99}"#),
                ),
            ],
            source_url: Some("https://pact-broker.example.com".to_string()),
            created_at: Utc::now(),
        };

        let stubs = vec![
            // Stub for /api/users returns 500 instead of 200
            make_stub(
                HttpMethod::Get,
                "/api/users",
                500,
                Some(serde_json::json!({"name": "John"})),
            ),
            // No stub for /api/orders (endpoint not mocked)
            // Stub for /api/products with price as string instead of number
            make_stub(
                HttpMethod::Get,
                "/api/products",
                200,
                Some(serde_json::json!({"price": "19.99"})),
            ),
        ];

        let report = ContractValidator::validate(&contract, &stubs);

        // Should be Broken because of EndpointNotMocked
        assert_eq!(report.status, DriftStatus::Broken);
        assert_eq!(report.contract_id, contract.id);

        // Verify we have all expected drift types
        let drift_types: Vec<&DriftType> = report.drifts.iter().map(|d| &d.drift_type).collect();
        assert!(
            drift_types.contains(&&DriftType::StatusCodeChanged),
            "should detect status code change"
        );
        assert!(
            drift_types.contains(&&DriftType::EndpointNotMocked),
            "should detect unmocked endpoint"
        );
        assert!(
            drift_types.contains(&&DriftType::BodyFieldTypeChanged),
            "should detect body field type change"
        );

        // Should have at least 3 drifts
        assert!(report.drifts.len() >= 3, "expected at least 3 drifts, got {}", report.drifts.len());
    }
}
