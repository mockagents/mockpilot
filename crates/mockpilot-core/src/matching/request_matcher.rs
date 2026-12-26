use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

use super::match_result::WeightedMatchResult;
use super::pattern::StringPattern;
use super::MatchResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Delete,
    Patch,
    Head,
    Options,
    Trace,
    Any,
}

impl fmt::Display for HttpMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpMethod::Get => write!(f, "GET"),
            HttpMethod::Post => write!(f, "POST"),
            HttpMethod::Put => write!(f, "PUT"),
            HttpMethod::Delete => write!(f, "DELETE"),
            HttpMethod::Patch => write!(f, "PATCH"),
            HttpMethod::Head => write!(f, "HEAD"),
            HttpMethod::Options => write!(f, "OPTIONS"),
            HttpMethod::Trace => write!(f, "TRACE"),
            HttpMethod::Any => write!(f, "ANY"),
        }
    }
}

impl std::str::FromStr for HttpMethod {
    /// Parsing is infallible: any unrecognized method maps to `HttpMethod::Any`.
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.to_uppercase().as_str() {
            "GET" => HttpMethod::Get,
            "POST" => HttpMethod::Post,
            "PUT" => HttpMethod::Put,
            "DELETE" => HttpMethod::Delete,
            "PATCH" => HttpMethod::Patch,
            "HEAD" => HttpMethod::Head,
            "OPTIONS" => HttpMethod::Options,
            "TRACE" => HttpMethod::Trace,
            _ => HttpMethod::Any,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum UrlPattern {
    /// Exact URL match (including query string)
    Url(String),
    /// Exact path match (ignoring query string)
    UrlPath(String),
    /// Regex match on full URL
    UrlRegex(String),
    /// Regex match on path only
    UrlPathRegex(String),
    /// Path template with parameters, e.g., /users/{id}/posts/{postId}
    UrlPathTemplate(String),
    /// Match any URL
    Any,
}

impl UrlPattern {
    pub fn matches(&self, url: &str) -> MatchResult {
        let path = url.split('?').next().unwrap_or(url);

        match self {
            UrlPattern::Url(expected) => {
                if url == expected {
                    MatchResult::exact()
                } else {
                    MatchResult::no_match(format!("URL '{}' != '{}'", url, expected))
                }
            }

            UrlPattern::UrlPath(expected) => {
                if path == expected {
                    MatchResult::exact()
                } else {
                    MatchResult::no_match(format!("Path '{}' != '{}'", path, expected))
                }
            }

            UrlPattern::UrlRegex(pattern) => match super::pattern::cached_regex(pattern) {
                Ok(re) => {
                    if re.is_match(url) {
                        MatchResult::exact()
                    } else {
                        MatchResult::no_match(format!("URL '{}' doesn't match regex", url))
                    }
                }
                Err(e) => MatchResult::no_match(format!("Invalid regex: {}", e)),
            },

            UrlPattern::UrlPathRegex(pattern) => match super::pattern::cached_regex(pattern) {
                Ok(re) => {
                    if re.is_match(path) {
                        MatchResult::exact()
                    } else {
                        MatchResult::no_match(format!("Path '{}' doesn't match regex", path))
                    }
                }
                Err(e) => MatchResult::no_match(format!("Invalid regex: {}", e)),
            },

            UrlPattern::UrlPathTemplate(template) => {
                if match_path_template(template, path) {
                    MatchResult::exact()
                } else {
                    MatchResult::no_match(format!(
                        "Path '{}' doesn't match template '{}'",
                        path, template
                    ))
                }
            }

            UrlPattern::Any => MatchResult::exact(),
        }
    }

    /// Extract the static path from this pattern (for trie insertion).
    /// Returns None if the pattern uses regex or is too dynamic.
    pub fn static_path(&self) -> Option<&str> {
        match self {
            UrlPattern::Url(url) => Some(url.split('?').next().unwrap_or(url)),
            UrlPattern::UrlPath(path) => Some(path),
            _ => None,
        }
    }
}

/// Match a path template like /users/{id}/posts/{postId} against an actual path.
fn match_path_template(template: &str, path: &str) -> bool {
    let template_parts: Vec<&str> = template.split('/').collect();
    let path_parts: Vec<&str> = path.split('/').collect();

    if template_parts.len() != path_parts.len() {
        return false;
    }

    template_parts
        .iter()
        .zip(path_parts.iter())
        .all(|(t, p)| t.starts_with('{') && t.ends_with('}') || t == p)
}

/// Extract `{name}` -> value bindings by matching a path template against an
/// actual path. Returns `None` if the path doesn't structurally match.
fn extract_path_params(template: &str, path: &str) -> Option<HashMap<String, String>> {
    let template_parts: Vec<&str> = template.split('/').collect();
    let path_parts: Vec<&str> = path.split('/').collect();
    if template_parts.len() != path_parts.len() {
        return None;
    }
    let mut params = HashMap::new();
    for (t, p) in template_parts.iter().zip(path_parts.iter()) {
        if t.starts_with('{') && t.ends_with('}') {
            params.insert(t[1..t.len() - 1].to_string(), p.to_string());
        } else if t != p {
            return None;
        }
    }
    Some(params)
}

/// Full request pattern — matches incoming HTTP requests.
/// Uses weighted scoring with early termination on method/URL mismatch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestPattern {
    #[serde(default)]
    pub method: Option<HttpMethod>,
    pub url: UrlPattern,
    #[serde(default)]
    pub headers: HashMap<String, StringPattern>,
    #[serde(default)]
    pub query_params: HashMap<String, StringPattern>,
    #[serde(default)]
    pub cookies: HashMap<String, StringPattern>,
    #[serde(default)]
    pub body_patterns: Vec<StringPattern>,
    #[serde(default)]
    pub path_params: HashMap<String, StringPattern>,
}

/// Represents an incoming HTTP request for matching purposes.
#[derive(Debug, Clone)]
pub struct IncomingRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: HashMap<String, String>,
    pub query_params: HashMap<String, String>,
    pub cookies: HashMap<String, String>,
    pub body: Option<String>,
}

impl RequestPattern {
    /// Returns the name of the first not-yet-implemented `StringPattern` variant
    /// used anywhere in this request pattern (body, headers, query, cookies), or
    /// `None` if all patterns are supported. Lets the admin API reject such
    /// stubs at creation time instead of silently never matching.
    pub fn first_unsupported_pattern(&self) -> Option<&'static str> {
        self.unsupported_patterns().first().copied()
    }

    /// Names of all not-yet-implemented `StringPattern` variants used anywhere
    /// in this request pattern. Lets stub updates grandfather patterns a
    /// stored stub already carries from before validation was added.
    pub fn unsupported_patterns(&self) -> Vec<&'static str> {
        self.body_patterns
            .iter()
            .chain(self.headers.values())
            .chain(self.query_params.values())
            .chain(self.cookies.values())
            .filter_map(|p| p.first_unsupported())
            .collect()
    }

    /// Match an incoming request against this pattern.
    /// Uses weighted scoring: method (10.0), URL (10.0), headers (1.0), body (5.0).
    /// Early termination on method/URL mismatch.
    pub fn match_request(&self, request: &IncomingRequest) -> MatchResult {
        let mut results = Vec::new();

        // Method match (weight: 10.0) — check first for early termination
        if let Some(expected_method) = &self.method {
            if *expected_method != HttpMethod::Any {
                let method_result = if *expected_method == request.method {
                    MatchResult::exact()
                } else {
                    MatchResult::no_match(format!(
                        "Method {} != {}",
                        request.method, expected_method
                    ))
                };
                results.push(WeightedMatchResult {
                    result: method_result,
                    weight: 10.0,
                    field_name: "method".to_string(),
                });
            }
        }

        // URL match (weight: 10.0) — check second for early termination
        let url_result = self.url.matches(&request.url);
        results.push(WeightedMatchResult {
            result: url_result,
            weight: 10.0,
            field_name: "url".to_string(),
        });

        // Path params (weight: 2.0 each) — only extractable from a templated URL.
        if !self.path_params.is_empty() {
            let path = request.url.split('?').next().unwrap_or(&request.url);
            let captured = match &self.url {
                UrlPattern::UrlPathTemplate(template) => extract_path_params(template, path),
                _ => None,
            };
            for (name, pattern) in &self.path_params {
                let value = captured
                    .as_ref()
                    .and_then(|c| c.get(name))
                    .map(|s| s.as_str());
                let param_result = pattern.matches(value);
                results.push(WeightedMatchResult {
                    result: param_result,
                    weight: 2.0,
                    field_name: format!("path:{}", name),
                });
            }
        }

        // Headers (weight: 1.0 each)
        for (name, pattern) in &self.headers {
            let value = request.headers.get(&name.to_lowercase());
            let header_result = pattern.matches(value.map(|s| s.as_str()));
            results.push(WeightedMatchResult {
                result: header_result,
                weight: 1.0,
                field_name: format!("header:{}", name),
            });
        }

        // Query params (weight: 2.0 each)
        for (name, pattern) in &self.query_params {
            let value = request.query_params.get(name);
            let param_result = pattern.matches(value.map(|s| s.as_str()));
            results.push(WeightedMatchResult {
                result: param_result,
                weight: 2.0,
                field_name: format!("query:{}", name),
            });
        }

        // Cookies (weight: 1.0 each)
        for (name, pattern) in &self.cookies {
            let value = request.cookies.get(name);
            let cookie_result = pattern.matches(value.map(|s| s.as_str()));
            results.push(WeightedMatchResult {
                result: cookie_result,
                weight: 1.0,
                field_name: format!("cookie:{}", name),
            });
        }

        // Body patterns (weight: 5.0 each)
        for (i, pattern) in self.body_patterns.iter().enumerate() {
            let body_result = pattern.matches(request.body.as_deref());
            results.push(WeightedMatchResult {
                result: body_result,
                weight: 5.0,
                field_name: format!("body[{}]", i),
            });
        }

        MatchResult::aggregate_weighted(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_request(method: &str, url: &str) -> IncomingRequest {
        IncomingRequest {
            method: method.parse().unwrap_or(HttpMethod::Any),
            url: url.to_string(),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body: None,
        }
    }

    #[test]
    fn http_method_from_str_parses_case_insensitively() {
        assert_eq!("get".parse::<HttpMethod>().unwrap(), HttpMethod::Get);
        assert_eq!("POST".parse::<HttpMethod>().unwrap(), HttpMethod::Post);
        assert_eq!("Delete".parse::<HttpMethod>().unwrap(), HttpMethod::Delete);
        // Unknown methods map to Any (parsing is infallible).
        assert_eq!("WEIRD".parse::<HttpMethod>().unwrap(), HttpMethod::Any);
    }

    #[test]
    fn path_params_constraints_are_evaluated() {
        let mut path_params = HashMap::new();
        path_params.insert(
            "id".to_string(),
            StringPattern::Matches(r"^\d+$".to_string()),
        );
        let pattern = RequestPattern {
            method: Some(HttpMethod::Get),
            url: UrlPattern::UrlPathTemplate("/users/{id}".to_string()),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params,
        };

        assert!(
            pattern
                .match_request(&make_request("GET", "/users/42"))
                .is_exact
        );
        assert!(
            !pattern
                .match_request(&make_request("GET", "/users/alice"))
                .is_exact
        );
    }

    #[test]
    fn exact_url_match() {
        let pattern = RequestPattern {
            method: Some(HttpMethod::Get),
            url: UrlPattern::UrlPath("/api/users".to_string()),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        };

        let request = make_request("GET", "/api/users");
        assert!(pattern.match_request(&request).is_exact);
    }

    #[test]
    fn method_mismatch() {
        let pattern = RequestPattern {
            method: Some(HttpMethod::Post),
            url: UrlPattern::UrlPath("/api/users".to_string()),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        };

        let request = make_request("GET", "/api/users");
        assert!(!pattern.match_request(&request).is_exact);
    }

    #[test]
    fn url_path_template() {
        let pattern = RequestPattern {
            method: Some(HttpMethod::Get),
            url: UrlPattern::UrlPathTemplate("/api/users/{id}".to_string()),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        };

        let request = make_request("GET", "/api/users/123");
        assert!(pattern.match_request(&request).is_exact);

        let request2 = make_request("GET", "/api/users/123/posts");
        assert!(!pattern.match_request(&request2).is_exact);
    }

    #[test]
    fn header_matching() {
        let mut headers = HashMap::new();
        headers.insert(
            "content-type".to_string(),
            StringPattern::Contains("json".to_string()),
        );

        let pattern = RequestPattern {
            method: Some(HttpMethod::Post),
            url: UrlPattern::UrlPath("/api/users".to_string()),
            headers,
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![],
            path_params: HashMap::new(),
        };

        let mut request = make_request("POST", "/api/users");
        request
            .headers
            .insert("content-type".to_string(), "application/json".to_string());
        assert!(pattern.match_request(&request).is_exact);
    }

    #[test]
    fn body_matching() {
        let pattern = RequestPattern {
            method: Some(HttpMethod::Post),
            url: UrlPattern::UrlPath("/api/users".to_string()),
            headers: HashMap::new(),
            query_params: HashMap::new(),
            cookies: HashMap::new(),
            body_patterns: vec![StringPattern::EqualToJson {
                json: serde_json::json!({"name": "John"}),
                ignore_extra_elements: true,
                ignore_array_order: false,
            }],
            path_params: HashMap::new(),
        };

        let mut request = make_request("POST", "/api/users");
        request.body = Some(r#"{"name":"John","age":30}"#.to_string());
        assert!(pattern.match_request(&request).is_exact);
    }
}
