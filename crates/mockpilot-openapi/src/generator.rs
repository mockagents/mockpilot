use fake::faker::address::en::*;
use fake::faker::company::en::*;
use fake::faker::internet::en::*;
use fake::faker::lorem::en::*;
use fake::faker::name::en::*;
use fake::Fake;
use mockpilot_core::matching::request_matcher::{HttpMethod, RequestPattern, UrlPattern};
use mockpilot_core::stub::{ResponseBody, ResponseDefinition, StubMapping};
use openapiv3::*;
use rand::Rng;
use serde_json::{json, Value};
use std::collections::HashMap;

pub struct StubGenerator;

impl StubGenerator {
    /// Generate all supported operations, or reject the entire import.
    pub fn try_generate(api: &OpenAPI) -> Result<Vec<StubMapping>, crate::OpenApiError> {
        Self::generate_internal(api, true)
    }

    /// Best-effort generation for existing library callers. Unlike HTTP/CLI
    /// imports, this may omit operations that cannot be represented.
    pub fn generate(api: &OpenAPI) -> Vec<StubMapping> {
        Self::generate_internal(api, false).unwrap_or_default()
    }

    fn generate_internal(
        api: &OpenAPI,
        strict: bool,
    ) -> Result<Vec<StubMapping>, crate::OpenApiError> {
        let mut stubs = Vec::new();
        for (path, path_item) in &api.paths.paths {
            let path_item = match path_item {
                ReferenceOr::Item(item) => item,
                ReferenceOr::Reference { reference } => {
                    if strict {
                        return Err(crate::OpenApiError::GenerationError(format!(
                            "{path}: path item reference is unsupported: {reference}"
                        )));
                    }
                    continue;
                }
            };

            let operations = [
                ("GET", &path_item.get),
                ("POST", &path_item.post),
                ("PUT", &path_item.put),
                ("DELETE", &path_item.delete),
                ("PATCH", &path_item.patch),
            ];

            for (method, operation) in operations {
                if let Some(op) = operation {
                    match Self::generate_stub(api, path, method, &path_item.parameters, op, strict)
                    {
                        Ok(stub) => stubs.push(stub),
                        Err(error) if strict => return Err(error),
                        Err(_) => {}
                    }
                }
            }
        }
        Ok(stubs)
    }

    fn generate_stub(
        api: &OpenAPI,
        path: &str,
        method: &str,
        path_parameters: &[ReferenceOr<Parameter>],
        operation: &Operation,
        strict: bool,
    ) -> Result<StubMapping, crate::OpenApiError> {
        let (headers, query_params) = crate::parameters::patterns(api, path_parameters, operation)?;
        let invalid = |reason: &str| {
            crate::OpenApiError::GenerationError(format!("{method} {path}: {reason}"))
        };

        let (status_code, response) = Self::find_success_response(operation)
            .ok_or_else(|| invalid("operation has no response"))?;
        if strict && !(100..=599).contains(&status_code) {
            return Err(invalid("response status is outside the HTTP status range"));
        }
        let response = Self::resolve_response(api, response)
            .ok_or_else(|| invalid("selected response reference is unresolved or cyclic"))?;

        // A missing top-level JSON schema reference previously produced a
        // successful, bodyless stub. Reject it on the strict import path.
        if strict {
            if let Some(ReferenceOr::Reference { reference }) = response
                .content
                .get("application/json")
                .and_then(|media| media.schema.as_ref())
            {
                if Self::resolve_schema(api, reference).is_none() {
                    return Err(invalid(
                        "selected JSON response schema reference is unresolved",
                    ));
                }
            }
        }

        // Generate response body from schema
        let body = Self::generate_response_body(api, response);

        // Build response headers from spec
        let mut resp_headers = HashMap::new();
        if body.is_some() {
            resp_headers.insert(
                "Content-Type".to_string(),
                vec!["application/json".to_string()],
            );
        }

        let name = operation
            .operation_id
            .clone()
            .unwrap_or_else(|| format!("{} {}", method, path));

        let request = RequestPattern {
            method: Some(method.parse().unwrap_or(HttpMethod::Any)),
            // OpenAPI paths with parameters must use the dynamic router, not
            // the literal-path index (e.g. /users/{id} must match /users/42).
            url: if path.contains('{') {
                UrlPattern::UrlPathTemplate(path.to_string())
            } else {
                UrlPattern::UrlPath(path.to_string())
            },
            headers,
            query_params,
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        };

        let response_def = ResponseDefinition {
            status: status_code,
            status_message: None,
            headers: resp_headers,
            body: body.map(ResponseBody::Json),
            delay: None,
            fault: None,
            transformers: vec![],
            proxy_base_url: None,
        };

        let mut stub = StubMapping::new(request, response_def);
        stub.name = Some(name);
        Ok(stub)
    }

    fn resolve_response<'a>(
        api: &'a OpenAPI,
        mut response: &'a ReferenceOr<Response>,
    ) -> Option<&'a Response> {
        let mut visited = std::collections::HashSet::new();
        loop {
            match response {
                ReferenceOr::Item(value) => return Some(value),
                ReferenceOr::Reference { reference } => {
                    if !visited.insert(reference) {
                        return None;
                    }
                    let name = reference.strip_prefix("#/components/responses/")?;
                    if name.is_empty() || name.contains('/') {
                        return None;
                    }
                    let name = name.replace("~1", "/").replace("~0", "~");
                    response = api.components.as_ref()?.responses.get(&name)?;
                }
            }
        }
    }

    fn find_success_response(operation: &Operation) -> Option<(u16, &ReferenceOr<Response>)> {
        // Look for 200, 201, or first 2xx response
        for code in &["200", "201", "202", "204"] {
            if let Some(resp) = operation
                .responses
                .responses
                .get(&StatusCode::Code(code.parse().unwrap()))
            {
                return Some((code.parse().unwrap(), resp));
            }
        }

        // Fall back to default or first response
        if let Some(resp) = &operation.responses.default {
            return Some((200, resp));
        }

        operation
            .responses
            .responses
            .iter()
            .next()
            .map(|(code, resp)| {
                let status = match code {
                    StatusCode::Code(c) => *c,
                    StatusCode::Range(_) => 200,
                };
                (status, resp)
            })
    }

    fn generate_response_body(api: &OpenAPI, response: &Response) -> Option<Value> {
        // Look for application/json content
        let media = response.content.get("application/json")?;
        let schema = media.schema.as_ref()?;

        match schema {
            ReferenceOr::Item(schema) => Some(Self::generate_from_schema(api, schema, 0)),
            ReferenceOr::Reference { reference } => {
                let resolved = Self::resolve_schema(api, reference)?;
                Some(Self::generate_from_schema(api, resolved, 0))
            }
        }
    }

    fn resolve_schema<'a>(api: &'a OpenAPI, reference: &str) -> Option<&'a Schema> {
        let mut reference = reference;
        let mut visited = std::collections::HashSet::new();
        loop {
            if !visited.insert(reference.to_string()) {
                return None;
            }
            let name = reference.strip_prefix("#/components/schemas/")?;
            if name.is_empty() || name.contains('/') {
                return None;
            }
            let name = name.replace("~1", "/").replace("~0", "~");
            match api.components.as_ref()?.schemas.get(&name)? {
                ReferenceOr::Item(value) => return Some(value),
                ReferenceOr::Reference { reference: next } => reference = next,
            }
        }
    }

    /// Generate fake JSON data from a schema definition.
    /// Uses property names to infer semantic types for realistic data.
    fn generate_from_schema(api: &OpenAPI, schema: &Schema, depth: u8) -> Value {
        if depth > 5 {
            return Value::Null; // Prevent infinite recursion
        }

        match &schema.schema_kind {
            SchemaKind::Type(Type::Object(obj)) => {
                let mut map = serde_json::Map::new();
                for (name, prop) in &obj.properties {
                    let value = match prop {
                        ReferenceOr::Item(inner) => {
                            // Unbox the Schema from the Box
                            Self::generate_from_schema(api, inner, depth + 1)
                        }
                        ReferenceOr::Reference { reference } => {
                            if let Some(resolved) = Self::resolve_schema(api, reference) {
                                Self::generate_from_schema(api, resolved, depth + 1)
                            } else {
                                Value::Null
                            }
                        }
                    };
                    map.insert(name.clone(), value);
                }
                Value::Object(map)
            }

            SchemaKind::Type(Type::Array(arr)) => {
                let item = match &arr.items {
                    Some(ReferenceOr::Item(schema)) => {
                        Self::generate_from_schema(api, schema, depth + 1)
                    }
                    Some(ReferenceOr::Reference { reference }) => {
                        if let Some(resolved) = Self::resolve_schema(api, reference) {
                            Self::generate_from_schema(api, resolved, depth + 1)
                        } else {
                            Value::Null
                        }
                    }
                    None => Value::Null,
                };
                // Generate 2-3 items
                let count = rand::rng().random_range(2..=3);
                let items: Vec<Value> = (0..count)
                    .map(|_| {
                        // Re-generate for each item to get different values
                        match &arr.items {
                            Some(ReferenceOr::Item(schema)) => {
                                Self::generate_from_schema(api, schema, depth + 1)
                            }
                            Some(ReferenceOr::Reference { reference }) => {
                                if let Some(resolved) = Self::resolve_schema(api, reference) {
                                    Self::generate_from_schema(api, resolved, depth + 1)
                                } else {
                                    item.clone()
                                }
                            }
                            None => item.clone(),
                        }
                    })
                    .collect();
                Value::Array(items)
            }

            SchemaKind::Type(Type::String(string_type)) => {
                // Check for enum values first
                let non_null_enums: Vec<&String> = string_type
                    .enumeration
                    .iter()
                    .filter_map(|e| e.as_ref())
                    .collect();
                if !non_null_enums.is_empty() {
                    let idx = rand::rng().random_range(0..non_null_enums.len());
                    return json!(non_null_enums[idx]);
                }

                // Check format
                let format_str = format!("{:?}", string_type.format);
                let format_lower = format_str.to_lowercase();
                if format_lower.contains("datetime") || format_lower.contains("date-time") {
                    json!(chrono::Utc::now().to_rfc3339())
                } else if format_lower.contains("date") {
                    json!(chrono::Utc::now().format("%Y-%m-%d").to_string())
                } else if format_lower.contains("email") {
                    let email: String = SafeEmail().fake();
                    json!(email)
                } else if format_lower.contains("uri") || format_lower.contains("url") {
                    let word: String = Word().fake();
                    json!(format!("https://example.com/{}", word))
                } else if format_lower.contains("uuid") {
                    json!(uuid::Uuid::new_v4().to_string())
                } else if format_lower.contains("ipv4") {
                    let ip: String = IPv4().fake();
                    json!(ip)
                } else if format_lower.contains("ipv6") {
                    let ip: String = IPv6().fake();
                    json!(ip)
                } else {
                    json!(generate_string_for_name(""))
                }
            }

            SchemaKind::Type(Type::Number(_)) => {
                let n: f64 = rand::rng().random_range(1.0..100.0);
                json!((n * 100.0).round() / 100.0)
            }

            SchemaKind::Type(Type::Integer(_)) => {
                let n: i64 = rand::rng().random_range(1..1000);
                json!(n)
            }

            SchemaKind::Type(Type::Boolean(_)) => {
                json!(rand::rng().random_bool(0.5))
            }

            _ => Value::Null,
        }
    }
}

/// Generate a realistic string value based on the property name.
fn generate_string_for_name(name: &str) -> String {
    let lower = name.to_lowercase();
    if lower.contains("email") {
        SafeEmail().fake()
    } else if lower.contains("name") && lower.contains("first") {
        FirstName().fake()
    } else if lower.contains("name") && lower.contains("last") {
        LastName().fake()
    } else if lower.contains("name") {
        Name().fake()
    } else if lower.contains("phone") || lower.contains("tel") {
        "+1-555-0100".to_string()
    } else if lower.contains("city") {
        CityName().fake()
    } else if lower.contains("country") {
        CountryName().fake()
    } else if lower.contains("company") || lower.contains("org") {
        CompanyName().fake()
    } else if lower.contains("url") || lower.contains("link") || lower.contains("website") {
        let word: String = Word().fake();
        format!("https://example.com/{}", word)
    } else if lower.contains("description") || lower.contains("bio") || lower.contains("about") {
        Sentence(5..10).fake()
    } else if lower.contains("title") || lower.contains("subject") {
        let words: Vec<String> = Words(3..6).fake();
        words.join(" ")
    } else {
        let word: String = Word().fake();
        word
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OpenApiParser;

    #[test]
    fn strict_import_rejects_unrepresentable_operations_instead_of_returning_partial_stubs() {
        for invalid in [
            json!({"get":{"responses":{}}}),
            json!({"get":{"responses":{"200":{"$ref":"#/components/responses/Missing"}}}}),
            json!({"$ref":"#/paths/Missing"}),
            json!({"get":{"responses":{"200":{"description":"ok","content":{
                "application/json":{"schema":{"$ref":"#/components/schemas/Missing"}}
            }}}}}),
        ] {
            let spec = json!({
                "openapi":"3.0.3", "info":{"title":"atomic","version":"1"},
                "paths":{
                    "/first":{"get":{"responses":{"200":{"description":"ok"}}}},
                    "/second":invalid
                }
            });
            let error = crate::import_from_string(&spec.to_string()).unwrap_err();
            assert!(error.to_string().contains("/second"), "{error}");
        }
    }

    #[test]
    fn strict_import_resolves_local_response_and_schema_reference_chains() {
        let spec = json!({
            "openapi":"3.0.3", "info":{"title":"references","version":"1"},
            "paths":{"/items/{id}":{"get":{"responses":{"200":{
                "$ref":"#/components/responses/Alias"
            }}}}},
            "components":{
                "responses":{
                    "Alias":{"$ref":"#/components/responses/Result~1V1"},
                    "Result/V1":{"description":"ok", "content":{"application/json":{
                        "schema":{"$ref":"#/components/schemas/Alias"}
                    }}}
                },
                "schemas":{
                    "Alias":{"$ref":"#/components/schemas/Marker"},
                    "Marker":{"type":"string","enum":["imported"]}
                }
            }
        });
        let stubs = crate::import_from_string(&spec.to_string()).unwrap();
        assert_eq!(stubs.len(), 1);
        assert!(matches!(
            &stubs[0].request.url,
            UrlPattern::UrlPathTemplate(path) if path == "/items/{id}"
        ));
        assert!(matches!(
            &stubs[0].response.body,
            Some(ResponseBody::Json(value)) if value == &json!("imported")
        ));
    }

    #[test]
    fn strict_import_rejects_selected_reference_cycles() {
        let mut spec = json!({
            "openapi":"3.0.3", "info":{"title":"cycles","version":"1"},
            "paths":{"/items":{"get":{"responses":{"200":{
                "$ref":"#/components/responses/Loop"
            }}}}},
            "components":{
                "responses":{"Loop":{"$ref":"#/components/responses/Loop"}},
                "schemas":{"Loop":{"$ref":"#/components/schemas/Loop"}}
            }
        });
        assert!(crate::import_from_string(&spec.to_string()).is_err());
        spec["paths"]["/items"]["get"]["responses"]["200"] = json!({
            "description":"ok","content":{"application/json":{
                "schema":{"$ref":"#/components/schemas/Loop"}
            }}
        });
        assert!(crate::import_from_string(&spec.to_string()).is_err());
    }

    #[test]
    fn best_effort_library_generation_retains_valid_operations() {
        let spec = json!({
            "openapi":"3.0.3", "info":{"title":"legacy","version":"1"},
            "paths":{
                "/first":{"get":{"responses":{"200":{"description":"ok"}}}},
                "/second":{"get":{"responses":{"200":{"$ref":"#/components/responses/Missing"}}}}
            }
        });
        let api = OpenApiParser::parse(&spec.to_string()).unwrap();
        let stubs = StubGenerator::generate(&api);
        assert_eq!(stubs.len(), 1);
        assert_eq!(stubs[0].name.as_deref(), Some("GET /first"));
        assert!(StubGenerator::try_generate(&api).is_err());
    }

    #[test]
    fn generate_stubs_from_spec() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Pet Store", "version": "1.0.0" },
            "paths": {
                "/pets": {
                    "get": {
                        "operationId": "listPets",
                        "responses": {
                            "200": {
                                "description": "A list of pets",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "type": "array",
                                            "items": {
                                                "type": "object",
                                                "properties": {
                                                    "id": { "type": "integer" },
                                                    "name": { "type": "string" },
                                                    "status": { "type": "string", "enum": ["available", "pending", "sold"] }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    },
                    "post": {
                        "operationId": "createPet",
                        "responses": {
                            "201": {
                                "description": "Pet created",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "type": "object",
                                            "properties": {
                                                "id": { "type": "integer" },
                                                "name": { "type": "string" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
                "/pets/{petId}": {
                    "get": {
                        "operationId": "getPet",
                        "responses": {
                            "200": {
                                "description": "A pet",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "type": "object",
                                            "properties": {
                                                "id": { "type": "integer" },
                                                "name": { "type": "string" },
                                                "email": { "type": "string", "format": "email" },
                                                "createdAt": { "type": "string", "format": "date-time" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        assert_eq!(stubs.len(), 3);

        // Check first stub (GET /pets)
        let get_pets = stubs
            .iter()
            .find(|s| s.name.as_deref() == Some("listPets"))
            .unwrap();
        assert_eq!(get_pets.response.status, 200);
        assert!(get_pets.response.body.is_some());

        // Check that the response body is a JSON array
        if let Some(ResponseBody::Json(body)) = &get_pets.response.body {
            assert!(body.is_array());
            let arr = body.as_array().unwrap();
            assert!(arr.len() >= 2);
            // Check that each item has the expected fields
            let first = &arr[0];
            assert!(first.get("id").is_some());
            assert!(first.get("name").is_some());
            assert!(first.get("status").is_some());
            // Status should be one of the enum values
            let status = first["status"].as_str().unwrap();
            assert!(["available", "pending", "sold"].contains(&status));
        }

        // Check POST stub
        let create_pet = stubs
            .iter()
            .find(|s| s.name.as_deref() == Some("createPet"))
            .unwrap();
        assert_eq!(create_pet.response.status, 201);

        // Check GET /pets/{petId} stub
        let get_pet = stubs
            .iter()
            .find(|s| s.name.as_deref() == Some("getPet"))
            .unwrap();
        if let Some(ResponseBody::Json(body)) = &get_pet.response.body {
            // Email should look like an email
            let email = body["email"].as_str().unwrap();
            assert!(email.contains('@'));
            // createdAt should look like a datetime
            let created = body["createdAt"].as_str().unwrap();
            assert!(created.contains('T'));
        }
    }

    #[test]
    fn generate_from_schema_with_refs() {
        let spec = r##"{
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "components": {
                "schemas": {
                    "User": {
                        "type": "object",
                        "properties": {
                            "id": { "type": "integer" },
                            "name": { "type": "string" },
                            "email": { "type": "string", "format": "email" }
                        }
                    }
                }
            },
            "paths": {
                "/users": {
                    "get": {
                        "responses": {
                            "200": {
                                "description": "Users list",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "type": "array",
                                            "items": { "$ref": "#/components/schemas/User" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"##;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        assert_eq!(stubs.len(), 1);
        if let Some(ResponseBody::Json(body)) = &stubs[0].response.body {
            assert!(body.is_array());
            let first = &body.as_array().unwrap()[0];
            assert!(first.get("id").is_some());
            assert!(first.get("name").is_some());
            assert!(first["email"].as_str().unwrap().contains('@'));
        }
    }

    #[test]
    fn test_generate_stubs_multiple_endpoints() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Multi", "version": "1.0.0" },
            "paths": {
                "/users": {
                    "get": {
                        "operationId": "listUsers",
                        "responses": {
                            "200": {
                                "description": "OK",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "type": "array",
                                            "items": { "type": "object", "properties": { "id": { "type": "integer" } } }
                                        }
                                    }
                                }
                            }
                        }
                    },
                    "post": {
                        "operationId": "createUser",
                        "responses": {
                            "201": {
                                "description": "Created",
                                "content": {
                                    "application/json": {
                                        "schema": { "type": "object", "properties": { "id": { "type": "integer" } } }
                                    }
                                }
                            }
                        }
                    }
                },
                "/orders": {
                    "get": {
                        "operationId": "listOrders",
                        "responses": {
                            "200": {
                                "description": "OK",
                                "content": {
                                    "application/json": {
                                        "schema": { "type": "array", "items": { "type": "object", "properties": { "orderId": { "type": "integer" } } } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        assert!(
            stubs.len() >= 3,
            "Expected at least 3 stubs, got {}",
            stubs.len()
        );
        let names: Vec<_> = stubs.iter().filter_map(|s| s.name.as_deref()).collect();
        assert!(names.contains(&"listUsers"));
        assert!(names.contains(&"createUser"));
        assert!(names.contains(&"listOrders"));
    }

    #[test]
    fn test_generate_stub_path_parameters() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {
                "/users/{id}": {
                    "get": {
                        "operationId": "getUser",
                        "parameters": [
                            { "name": "id", "in": "path", "required": true, "schema": { "type": "integer" } }
                        ],
                        "responses": {
                            "200": {
                                "description": "A user",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "type": "object",
                                            "properties": {
                                                "id": { "type": "integer" },
                                                "name": { "type": "string" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        assert_eq!(stubs.len(), 1);
        let stub = &stubs[0];
        // Exercise the same candidate lookup and matcher used when serving.
        let mut router = mockpilot_core::matching::StubRouter::new();
        router.rebuild(&stubs);
        let request = mockpilot_core::matching::request_matcher::IncomingRequest {
            method: HttpMethod::Get,
            url: "/users/42?expand=posts".to_string(),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body: None,
        };
        assert_eq!(router.find_candidates(&request), vec![stub.id]);
        assert!(stub.request.match_request(&request).is_exact);
        assert!(!stub.request.url.matches("/users/42/posts").is_exact);
        assert!(!stub.request.url.matches("/accounts/42").is_exact);
    }

    #[test]
    fn test_generate_stub_post_method() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {
                "/items": {
                    "post": {
                        "operationId": "createItem",
                        "responses": {
                            "201": {
                                "description": "Created",
                                "content": {
                                    "application/json": {
                                        "schema": { "type": "object", "properties": { "id": { "type": "integer" } } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        assert_eq!(stubs.len(), 1);
        assert_eq!(stubs[0].request.method, Some(HttpMethod::Post));
    }

    #[test]
    fn test_generate_stub_different_status_codes() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {
                "/items": {
                    "post": {
                        "operationId": "createItem",
                        "responses": {
                            "201": {
                                "description": "Created",
                                "content": {
                                    "application/json": {
                                        "schema": { "type": "object", "properties": { "id": { "type": "integer" } } }
                                    }
                                }
                            }
                        }
                    }
                },
                "/accepted": {
                    "post": {
                        "operationId": "asyncJob",
                        "responses": {
                            "202": {
                                "description": "Accepted",
                                "content": {
                                    "application/json": {
                                        "schema": { "type": "object", "properties": { "jobId": { "type": "string" } } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        let create_stub = stubs
            .iter()
            .find(|s| s.name.as_deref() == Some("createItem"))
            .unwrap();
        assert_eq!(create_stub.response.status, 201);

        let async_stub = stubs
            .iter()
            .find(|s| s.name.as_deref() == Some("asyncJob"))
            .unwrap();
        assert_eq!(async_stub.response.status, 202);
    }

    #[test]
    fn test_generate_stub_with_response_headers() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {
                "/data": {
                    "get": {
                        "operationId": "getData",
                        "responses": {
                            "200": {
                                "description": "OK",
                                "content": {
                                    "application/json": {
                                        "schema": { "type": "object", "properties": { "value": { "type": "string" } } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        assert_eq!(stubs.len(), 1);
        // When there is a JSON body, the generator should set Content-Type header
        let headers = &stubs[0].response.headers;
        assert!(headers.contains_key("Content-Type"));
        assert_eq!(
            headers["Content-Type"],
            vec!["application/json".to_string()]
        );
    }

    #[test]
    fn test_generate_stub_array_response() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {
                "/tags": {
                    "get": {
                        "operationId": "listTags",
                        "responses": {
                            "200": {
                                "description": "A list of tags",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "type": "array",
                                            "items": {
                                                "type": "object",
                                                "properties": {
                                                    "id": { "type": "integer" },
                                                    "label": { "type": "string" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        assert_eq!(stubs.len(), 1);
        if let Some(ResponseBody::Json(body)) = &stubs[0].response.body {
            assert!(body.is_array(), "Expected array response body");
            let arr = body.as_array().unwrap();
            assert!(arr.len() >= 2, "Expected at least 2 items in array");
            for item in arr {
                assert!(item.is_object(), "Each array item should be an object");
                assert!(item.get("id").is_some(), "Each item should have 'id'");
                assert!(item.get("label").is_some(), "Each item should have 'label'");
            }
        } else {
            panic!("Expected JSON body in response");
        }
    }

    #[test]
    fn test_generate_stub_nested_object() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {
                "/profile": {
                    "get": {
                        "operationId": "getProfile",
                        "responses": {
                            "200": {
                                "description": "User profile",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "type": "object",
                                            "properties": {
                                                "username": { "type": "string" },
                                                "address": {
                                                    "type": "object",
                                                    "properties": {
                                                        "street": { "type": "string" },
                                                        "city": { "type": "string" },
                                                        "zip": { "type": "string" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        assert_eq!(stubs.len(), 1);
        if let Some(ResponseBody::Json(body)) = &stubs[0].response.body {
            assert!(body.is_object());
            assert!(body.get("username").is_some());
            let address = body.get("address").expect("Expected 'address' field");
            assert!(address.is_object(), "address should be a nested object");
            assert!(
                address.get("street").is_some(),
                "address should have 'street'"
            );
            assert!(address.get("city").is_some(), "address should have 'city'");
            assert!(address.get("zip").is_some(), "address should have 'zip'");
        } else {
            panic!("Expected JSON body in response");
        }
    }

    #[test]
    fn test_generate_stub_enum_values() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Test", "version": "1.0.0" },
            "paths": {
                "/tickets": {
                    "get": {
                        "operationId": "listTickets",
                        "responses": {
                            "200": {
                                "description": "Tickets",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "type": "object",
                                            "properties": {
                                                "id": { "type": "integer" },
                                                "priority": {
                                                    "type": "string",
                                                    "enum": ["low", "medium", "high", "critical"]
                                                },
                                                "status": {
                                                    "type": "string",
                                                    "enum": ["open", "in_progress", "closed"]
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        assert_eq!(stubs.len(), 1);
        if let Some(ResponseBody::Json(body)) = &stubs[0].response.body {
            let priority = body["priority"].as_str().unwrap();
            assert!(
                ["low", "medium", "high", "critical"].contains(&priority),
                "priority '{}' should be one of the enum values",
                priority
            );
            let status = body["status"].as_str().unwrap();
            assert!(
                ["open", "in_progress", "closed"].contains(&status),
                "status '{}' should be one of the enum values",
                status
            );
        } else {
            panic!("Expected JSON body in response");
        }
    }

    // ── Edge-case tests ──

    #[test]
    fn test_generate_from_empty_paths() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Empty", "version": "1.0.0" },
            "paths": {}
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);
        assert!(
            stubs.is_empty(),
            "Expected no stubs from empty paths, got {}",
            stubs.len()
        );
    }

    #[test]
    fn test_generate_from_error_only_responses() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "Errors Only", "version": "1.0.0" },
            "paths": {
                "/items": {
                    "get": {
                        "operationId": "getItems",
                        "responses": {
                            "404": {
                                "description": "Not found",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "type": "object",
                                            "properties": {
                                                "error": { "type": "string" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        // The generator should fall back to the first available response (404)
        assert_eq!(stubs.len(), 1, "Expected 1 stub from error-only response");
        assert_eq!(stubs[0].response.status, 404);
        assert!(stubs[0].response.body.is_some(), "Stub should have a body");
    }

    #[test]
    fn test_missing_ref_graceful() {
        let spec = r##"{
            "openapi": "3.0.0",
            "info": { "title": "Bad Ref", "version": "1.0.0" },
            "paths": {
                "/things": {
                    "get": {
                        "operationId": "getThings",
                        "responses": {
                            "200": {
                                "description": "OK",
                                "content": {
                                    "application/json": {
                                        "schema": {
                                            "$ref": "#/components/schemas/NonExistent"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"##;

        let api = OpenApiParser::parse(spec).unwrap();
        // Should not panic
        let stubs = StubGenerator::generate(&api);
        // The stub may or may not be generated depending on how the generator handles
        // a missing ref, but it must not panic.
        // If a stub is generated, its body should be None (ref could not be resolved)
        if !stubs.is_empty() {
            // Body should be None since the $ref couldn't be resolved
            assert!(
                stubs[0].response.body.is_none(),
                "Expected no body when $ref is unresolvable"
            );
        }
    }

    #[test]
    fn test_spec_with_no_response_body() {
        let spec = r#"{
            "openapi": "3.0.0",
            "info": { "title": "No Body", "version": "1.0.0" },
            "paths": {
                "/ping": {
                    "delete": {
                        "operationId": "deleteThing",
                        "responses": {
                            "204": {
                                "description": "No content"
                            }
                        }
                    }
                }
            }
        }"#;

        let api = OpenApiParser::parse(spec).unwrap();
        let stubs = StubGenerator::generate(&api);

        assert_eq!(stubs.len(), 1, "Expected 1 stub for no-body response");
        assert_eq!(stubs[0].response.status, 204);
        // Body should be None since the response has no content/schema
        assert!(
            stubs[0].response.body.is_none(),
            "Expected empty body for 204 response with no content"
        );
    }
}
