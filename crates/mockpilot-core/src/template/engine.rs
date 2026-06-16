use handlebars::Handlebars;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

use super::helpers;

/// Template engine for dynamic response generation.
/// Uses Handlebars syntax compatible with WireMock for easy migration.
///
/// Supported template variables:
/// - `{{request.url}}`, `{{request.path}}`, `{{request.method}}`
/// - `{{request.headers.Content-Type}}`, `{{request.query.param}}`
/// - `{{request.body}}`, `{{jsonPath request.body '$.field'}}`
/// - `{{now}}`, `{{now offset='3 days'}}`, `{{now format='yyyy-MM-dd'}}`
/// - `{{randomValue length=10 type='ALPHANUMERIC'}}`
/// - `{{faker 'name'}}`, `{{faker 'email'}}`, `{{faker 'uuid'}}`
/// - `{{math 1 '+' 2}}`, `{{#if}}`, `{{#each}}`
pub struct TemplateEngine {
    handlebars: Handlebars<'static>,
}

/// Context passed to templates when rendering a response.
#[derive(Debug, Clone, Serialize)]
pub struct TemplateContext {
    pub request: RequestContext,
}

#[derive(Debug, Clone, Serialize)]
pub struct RequestContext {
    pub url: String,
    pub path: String,
    pub method: String,
    pub headers: HashMap<String, String>,
    pub query: HashMap<String, String>,
    pub body: Option<String>,
    /// Parsed JSON body (if body is valid JSON)
    #[serde(rename = "bodyJson")]
    pub body_json: Option<Value>,
}

impl TemplateEngine {
    pub fn new() -> Self {
        let mut handlebars = Handlebars::new();
        handlebars.set_strict_mode(false);
        // Disable HTML escaping — we're generating API responses, not HTML
        handlebars.register_escape_fn(handlebars::no_escape);

        // Register custom helpers
        handlebars.register_helper("now", Box::new(helpers::NowHelper));
        handlebars.register_helper("randomValue", Box::new(helpers::RandomValueHelper));
        handlebars.register_helper("faker", Box::new(helpers::FakerHelper));
        handlebars.register_helper("jsonPath", Box::new(helpers::JsonPathHelper));
        handlebars.register_helper("math", Box::new(helpers::MathHelper));
        handlebars.register_helper("trim", Box::new(helpers::TrimHelper));
        handlebars.register_helper("base64", Box::new(helpers::Base64Helper));
        handlebars.register_helper("urlEncode", Box::new(helpers::UrlEncodeHelper));
        handlebars.register_helper("size", Box::new(helpers::SizeHelper));

        Self { handlebars }
    }

    /// Render a template string with the given context.
    pub fn render(&self, template: &str, context: &TemplateContext) -> Result<String, String> {
        self.handlebars
            .render_template(template, context)
            .map_err(|e| format!("Template error: {}", e))
    }

    /// Build a TemplateContext from request data.
    pub fn build_context(
        method: &str,
        url: &str,
        headers: &HashMap<String, String>,
        query_params: &HashMap<String, String>,
        body: Option<&str>,
    ) -> TemplateContext {
        let path = url.split('?').next().unwrap_or(url).to_string();
        let body_json = body.and_then(|b| serde_json::from_str(b).ok());

        TemplateContext {
            request: RequestContext {
                url: url.to_string(),
                path,
                method: method.to_string(),
                headers: headers.clone(),
                query: query_params.clone(),
                body: body.map(|s| s.to_string()),
                body_json,
            },
        }
    }
}

impl Default for TemplateEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_context() -> TemplateContext {
        TemplateContext {
            request: RequestContext {
                url: "/api/users/123?format=json".to_string(),
                path: "/api/users/123".to_string(),
                method: "GET".to_string(),
                headers: {
                    let mut h = HashMap::new();
                    h.insert("content-type".to_string(), "application/json".to_string());
                    h.insert("x-request-id".to_string(), "abc-123".to_string());
                    h
                },
                query: {
                    let mut q = HashMap::new();
                    q.insert("format".to_string(), "json".to_string());
                    q
                },
                body: Some(r#"{"name":"John","age":30}"#.to_string()),
                body_json: Some(serde_json::json!({"name": "John", "age": 30})),
            },
        }
    }

    #[test]
    fn render_request_url() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine.render("URL: {{request.url}}", &ctx).unwrap();
        assert_eq!(result, "URL: /api/users/123?format=json");
    }

    #[test]
    fn render_request_method() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine.render("Method: {{request.method}}", &ctx).unwrap();
        assert_eq!(result, "Method: GET");
    }

    #[test]
    fn render_request_path() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine.render("Path: {{request.path}}", &ctx).unwrap();
        assert_eq!(result, "Path: /api/users/123");
    }

    #[test]
    fn render_request_header() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine
            .render("ID: {{request.headers.x-request-id}}", &ctx)
            .unwrap();
        assert_eq!(result, "ID: abc-123");
    }

    #[test]
    fn render_query_param() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine
            .render("Format: {{request.query.format}}", &ctx)
            .unwrap();
        assert_eq!(result, "Format: json");
    }

    #[test]
    fn render_request_body() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine.render("Body: {{request.body}}", &ctx).unwrap();
        assert!(result.contains("John"));
    }

    #[test]
    fn render_now_helper() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine.render("{{now}}", &ctx).unwrap();
        // Should be an ISO timestamp
        assert!(result.contains("T"));
        assert!(result.len() > 10);
    }

    #[test]
    fn render_random_value() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine
            .render("{{randomValue length=8 type='ALPHANUMERIC'}}", &ctx)
            .unwrap();
        assert_eq!(result.len(), 8);
        assert!(result.chars().all(|c| c.is_alphanumeric()));
    }

    #[test]
    fn render_faker_name() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine.render("{{faker 'name'}}", &ctx).unwrap();
        assert!(!result.is_empty());
    }

    #[test]
    fn render_faker_email() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine.render("{{faker 'email'}}", &ctx).unwrap();
        assert!(result.contains('@'));
    }

    #[test]
    fn render_faker_uuid() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine.render("{{faker 'uuid'}}", &ctx).unwrap();
        assert_eq!(result.len(), 36); // UUID with hyphens
        assert!(result.contains('-'));
    }

    #[test]
    fn render_json_path() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine
            .render("Name: {{jsonPath request.body '$.name'}}", &ctx)
            .unwrap();
        assert_eq!(result, "Name: John");
    }

    #[test]
    fn render_math_helper() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine.render("{{math 10 '+' 5}}", &ctx).unwrap();
        assert_eq!(result, "15");
    }

    #[test]
    fn render_conditional() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let result = engine
            .render(
                "{{#if request.body}}Has body{{else}}No body{{/if}}",
                &ctx,
            )
            .unwrap();
        assert_eq!(result, "Has body");
    }

    #[test]
    fn render_complex_template() {
        let engine = TemplateEngine::new();
        let ctx = empty_context();
        let template = r#"{
  "id": "{{faker 'uuid'}}",
  "requestPath": "{{request.path}}",
  "timestamp": "{{now}}",
  "method": "{{request.method}}"
}"#;
        let result = engine.render(template, &ctx).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed["requestPath"], "/api/users/123");
        assert_eq!(parsed["method"], "GET");
        assert!(parsed["id"].as_str().unwrap().contains('-'));
    }

    #[test]
    fn build_context_parses_json_body() {
        let ctx = TemplateEngine::build_context(
            "POST",
            "/api/users",
            &HashMap::new(),
            &HashMap::new(),
            Some(r#"{"name":"Alice"}"#),
        );
        assert!(ctx.request.body_json.is_some());
        assert_eq!(ctx.request.body_json.unwrap()["name"], "Alice");
    }

    #[test]
    fn build_context_handles_non_json_body() {
        let ctx = TemplateEngine::build_context(
            "POST",
            "/api/data",
            &HashMap::new(),
            &HashMap::new(),
            Some("plain text body"),
        );
        assert!(ctx.request.body_json.is_none());
        assert_eq!(ctx.request.body.unwrap(), "plain text body");
    }
}
