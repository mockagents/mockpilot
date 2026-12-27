//! Compile the supported scalar query/header subset into native matchers.
use std::collections::{BTreeMap, HashMap, HashSet};

use mockpilot_core::matching::StringPattern;
use openapiv3::{
    OpenAPI, Operation, Parameter, ParameterSchemaOrContent, QueryStyle, ReferenceOr, Schema,
    SchemaKind, Type,
};

use crate::OpenApiError;

type Patterns = HashMap<String, StringPattern>;

fn error(message: impl Into<String>) -> OpenApiError {
    OpenApiError::ParameterError(message.into())
}

fn reference_name(reference: &str, prefix: &str) -> Result<String, OpenApiError> {
    reference
        .strip_prefix(prefix)
        .filter(|name| !name.is_empty() && !name.contains('/'))
        .map(|name| name.replace("~1", "/").replace("~0", "~"))
        .ok_or_else(|| {
            error(format!(
                "only local {prefix} references are supported: {reference}"
            ))
        })
}

fn parameter<'a>(
    api: &'a OpenAPI,
    mut item: &'a ReferenceOr<Parameter>,
) -> Result<&'a Parameter, OpenApiError> {
    let mut visited = HashSet::new();
    loop {
        match item {
            ReferenceOr::Item(value) => return Ok(value),
            ReferenceOr::Reference { reference } => {
                if !visited.insert(reference) {
                    return Err(error(format!("cyclic parameter reference: {reference}")));
                }
                let name = reference_name(reference, "#/components/parameters/")?;
                item = api
                    .components
                    .as_ref()
                    .and_then(|c| c.parameters.get(&name))
                    .ok_or_else(|| error(format!("unresolved parameter reference: {reference}")))?;
            }
        }
    }
}

fn schema<'a>(
    api: &'a OpenAPI,
    mut item: &'a ReferenceOr<Schema>,
) -> Result<&'a Schema, OpenApiError> {
    let mut visited = HashSet::new();
    loop {
        match item {
            ReferenceOr::Item(value) => return Ok(value),
            ReferenceOr::Reference { reference } => {
                if !visited.insert(reference) {
                    return Err(error(format!(
                        "cyclic parameter schema reference: {reference}"
                    )));
                }
                let name = reference_name(reference, "#/components/schemas/")?;
                item = api
                    .components
                    .as_ref()
                    .and_then(|c| c.schemas.get(&name))
                    .ok_or_else(|| {
                        error(format!(
                            "unresolved parameter schema reference: {reference}"
                        ))
                    })?;
            }
        }
    }
}

pub(crate) fn patterns(
    api: &OpenAPI,
    inherited: &[ReferenceOr<Parameter>],
    operation: &Operation,
) -> Result<(Patterns, Patterns), OpenApiError> {
    // Operation declarations replace inherited declarations by location/name.
    // HTTP header identity is case insensitive; query parameter identity is not.
    let mut effective = BTreeMap::new();
    for level in [inherited, operation.parameters.as_slice()] {
        let mut seen = HashSet::new();
        for item in level {
            let item = parameter(api, item)?;
            let (location, data, name) = match item {
                Parameter::Query { parameter_data, .. } => {
                    ("query", parameter_data, parameter_data.name.clone())
                }
                Parameter::Header { parameter_data, .. } => (
                    "header",
                    parameter_data,
                    parameter_data.name.to_ascii_lowercase(),
                ),
                _ => continue,
            };
            // OpenAPI reserves these headers for other parts of the contract.
            if location == "header"
                && ["accept", "content-type", "authorization"].contains(&name.as_str())
            {
                continue;
            }
            if data.name.is_empty() {
                return Err(error("parameter names cannot be empty"));
            }
            // HTTP names must be tokens. Never generate an impossible matcher
            // for a malformed field name (e.g. a name containing whitespace).
            if location == "header"
                && !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
            {
                return Err(error(format!("invalid HTTP header name: {}", data.name)));
            }
            let key = (location, name);
            if !seen.insert(key.clone()) {
                return Err(error(format!(
                    "duplicate {location} parameter: {}",
                    data.name
                )));
            }
            effective.insert(key, item);
        }
    }
    let (mut headers, mut query) = (HashMap::new(), HashMap::new());
    for ((location, name), parameter) in effective {
        if let Parameter::Query { style, .. } = parameter {
            if !matches!(style, QueryStyle::Form) {
                return Err(error(format!(
                    "query parameter {name}: only scalar form serialization is supported"
                )));
            }
        }
        let data = parameter.parameter_data_ref();
        let ParameterSchemaOrContent::Schema(reference) = &data.format else {
            return Err(error(format!(
                "{location} parameter {name}: content serialization is not supported"
            )));
        };
        let mut constraint = scalar_pattern(schema(api, reference)?)
            .map_err(|reason| error(format!("{location} parameter {name}: {reason}")))?;
        if matches!(parameter, Parameter::Query { allow_empty_value, .. } if *allow_empty_value != Some(true))
        {
            constraint = StringPattern::And(vec![
                StringPattern::Not(Box::new(StringPattern::EqualTo(String::new()))),
                constraint,
            ]);
        }
        let pattern = if data.required {
            constraint
        } else {
            StringPattern::Or(vec![StringPattern::Absent, constraint])
        };
        if location == "header" {
            headers.insert(name, pattern);
        } else {
            query.insert(name, pattern);
        }
    }
    Ok((headers, query))
}

fn scalar_pattern(schema: &Schema) -> Result<StringPattern, String> {
    if schema.schema_data.nullable {
        return Err("nullable parameter serialization is not supported".into());
    }
    let mut checks = vec![StringPattern::Present];
    match &schema.schema_kind {
        SchemaKind::Type(Type::String(value)) => {
            if let Some(pattern) = &value.pattern {
                regex::Regex::new(pattern).map_err(|e| format!("unsupported or invalid regex: {e}"))?;
                checks.push(StringPattern::Matches(pattern.clone()));
            }
            if value.min_length.is_some() || value.max_length.is_some() {
                let min = value.min_length.unwrap_or(0);
                if value.max_length.is_some_and(|max| max < min) {
                    return Err("minLength exceeds maxLength".into());
                }
                let max = value.max_length.map(|n| n.to_string()).unwrap_or_default();
                let pattern = format!(r"\A(?s:.{{{min},{max}}})\z");
                regex::Regex::new(&pattern).map_err(|e| format!("unsupported string length constraint: {e}"))?;
                checks.push(StringPattern::Matches(pattern));
            }
            add_enum(&mut checks, &value.enumeration)?;
        }
        SchemaKind::Type(Type::Integer(value)) => {
            if value.minimum.is_some() || value.maximum.is_some() || value.multiple_of.is_some()
                || value.exclusive_minimum || value.exclusive_maximum {
                return Err("numeric bounds/multiples are not supported by imported parameter matchers".into());
            }
            checks.push(StringPattern::Matches(r"\A-?[0-9]+\z".into()));
            add_enum(&mut checks, &value.enumeration)?;
        }
        SchemaKind::Type(Type::Boolean(value)) => {
            checks.push(StringPattern::Matches(r"\A(?:true|false)\z".into()));
            add_enum(&mut checks, &value.enumeration)?;
        }
        _ => return Err("supported parameter schemas are string, integer and boolean; arrays, objects, numbers and composed schemas require explicit native matchers".into()),
    }
    Ok(StringPattern::And(checks))
}

fn add_enum<T: ToString>(
    checks: &mut Vec<StringPattern>,
    values: &[Option<T>],
) -> Result<(), String> {
    if !values.is_empty() {
        let mut choices = Vec::new();
        for value in values {
            let value = value.as_ref().ok_or("null enum values are not supported")?;
            choices.push(StringPattern::EqualTo(value.to_string()));
        }
        checks.push(StringPattern::Or(choices));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockpilot_core::matching::request_matcher::{HttpMethod, IncomingRequest};
    use serde_json::json;

    fn spec(parameters: serde_json::Value) -> serde_json::Value {
        json!({"openapi":"3.0.3", "info":{"title":"parameters", "version":"1"},
            "paths":{"/items/{id}":{"get":{"parameters":parameters,
                "responses":{"200":{"description":"ok"}}}}}})
    }

    #[test]
    fn imported_parameters_enforce_required_optional_and_inherited_constraints() {
        let mut input = spec(json!([
            {"name":"mode", "in":"query", "required":true, "schema":{"type":"string", "enum":["new", "pending"]}},
            {"name":"enabled", "in":"query", "schema":{"type":"boolean"}},
            {"name":"X-Tenant", "in":"header", "required":true, "schema":{"type":"string", "pattern":"^[a-z]+$", "minLength":2, "maxLength":5}}
        ]));
        input["paths"]["/items/{id}"]["parameters"] = json!([
            {"name":"mode", "in":"query", "required":true, "schema":{"type":"string", "enum":["old"]}},
            {"name":"page", "in":"query", "schema":{"type":"integer"}}
        ]);
        let stub = crate::import_from_string(&input.to_string())
            .unwrap()
            .remove(0);
        let mut request = IncomingRequest {
            method: HttpMethod::Get,
            url: "/items/42".into(),
            headers: HashMap::from([("x-tenant".into(), "acme".into())]),
            query_params: HashMap::from([("mode".into(), "new".into())]),
            cookies: HashMap::new(),
            body: None,
        };
        assert!(stub.request.match_request(&request).is_exact);
        for (field, value) in [("mode", "old"), ("enabled", "yes"), ("page", "abc")] {
            let mut invalid = request.clone();
            invalid.query_params.insert(field.into(), value.into());
            assert!(!stub.request.match_request(&invalid).is_exact, "{field}");
        }
        request.query_params.insert("page".into(), "42".into());
        request.query_params.insert("enabled".into(), "true".into());
        assert!(stub.request.match_request(&request).is_exact);
        for value in ["A1", "a", "toolong"] {
            request.headers.insert("x-tenant".into(), value.into());
            assert!(!stub.request.match_request(&request).is_exact, "{value}");
        }
        request.headers.clear();
        assert!(!stub.request.match_request(&request).is_exact);
    }

    #[test]
    fn resolves_component_references_and_ignores_reserved_headers() {
        let mut input = spec(json!([
            {"$ref":"#/components/parameters/tenant~1name"},
            {"name":"Authorization", "in":"header", "required":true, "schema":{"type":"object"}}
        ]));
        input["components"] = json!({
            "parameters":{"tenant/name":{"name":"X-Tenant", "in":"header", "required":true, "schema":{"$ref":"#/components/schemas/Tenant"}}},
            "schemas":{"Tenant":{"type":"string", "enum":["acme"]}}
        });
        let stubs = crate::import_from_string(&input.to_string()).unwrap();
        assert_eq!(stubs[0].request.headers.len(), 1);
        assert!(
            stubs[0].request.headers["x-tenant"]
                .matches(Some("acme"))
                .is_exact
        );
        assert!(!stubs[0].request.headers["x-tenant"].matches(None).is_exact);
    }

    #[test]
    fn unsupported_or_invalid_parameter_constraints_fail_the_import() {
        for schema in [
            json!({"type":"string", "pattern":"["}),
            json!({"type":"string", "minLength":4, "maxLength":2}),
            json!({"type":"integer", "minimum":1}),
            json!({"type":"array", "items":{"type":"string"}}),
            json!({"$ref":"#/components/schemas/Missing"}),
        ] {
            let input = spec(json!([{"name":"value", "in":"query", "schema":schema}]));
            assert!(
                crate::import_from_string(&input.to_string()).is_err(),
                "{schema}"
            );
        }
        let input = spec(json!([{"$ref":"#/components/parameters/Missing"}]));
        assert!(crate::import_from_string(&input.to_string()).is_err());
    }

    #[test]
    fn cyclic_references_and_duplicate_parameters_fail_without_recursing() {
        let mut input = spec(json!([{"$ref":"#/components/parameters/loop"}]));
        input["components"] =
            json!({"parameters":{"loop":{"$ref":"#/components/parameters/loop"}}});
        assert!(crate::import_from_string(&input.to_string())
            .unwrap_err()
            .to_string()
            .contains("cyclic"));
        let duplicate = json!({"name":"X-Tenant", "in":"header", "schema":{"type":"string"}});
        let mut lower = duplicate.clone();
        lower["name"] = json!("x-tenant");
        let input = spec(json!([duplicate, lower]));
        assert!(crate::import_from_string(&input.to_string())
            .unwrap_err()
            .to_string()
            .contains("duplicate"));
    }

    #[test]
    fn imported_regex_uses_documented_rust_unicode_semantics() {
        let input = spec(json!([{"name":"digits", "in":"query", "required":true,
            "schema":{"type":"string", "pattern":r"^\d+$"}}]));
        let stub = crate::import_from_string(&input.to_string())
            .unwrap()
            .remove(0);
        let pattern = &stub.request.query_params["digits"];
        assert!(pattern.matches(Some("123")).is_exact);
        // This documents Rust's Unicode behavior, not ECMA-262 conformance.
        assert!(pattern.matches(Some("١٢٣")).is_exact);
        assert!(!pattern.matches(Some("abc")).is_exact);
    }

    #[test]
    fn rejects_invalid_header_names_without_restricting_query_names() {
        for name in ["x tenant", "x:tenant", "x\r\nother", "x-é"] {
            let input = spec(json!([{"name":name,"in":"header","schema":{"type":"string"}}]));
            assert!(
                crate::import_from_string(&input.to_string()).is_err(),
                "{name:?}"
            );
        }
        let input = spec(json!([
            {"name":"X-Tenant_1","in":"header","schema":{"type":"string"}},
            {"name":"filter[name]","in":"query","schema":{"type":"string"}}
        ]));
        let stubs = crate::import_from_string(&input.to_string()).unwrap();
        assert!(stubs[0].request.headers.contains_key("x-tenant_1"));
        assert!(stubs[0].request.query_params.contains_key("filter[name]"));
    }

    #[test]
    fn query_empty_values_require_opt_in_and_still_obey_schema() {
        for (allow_empty, expected) in [(false, false), (true, true)] {
            let input = spec(
                json!([{"name":"value", "in":"query", "allowEmptyValue":allow_empty,
                "schema":{"type":"string"}}]),
            );
            let stub = crate::import_from_string(&input.to_string())
                .unwrap()
                .remove(0);
            assert_eq!(
                stub.request.query_params["value"]
                    .matches(Some(""))
                    .is_exact,
                expected
            );
            assert!(stub.request.query_params["value"].matches(None).is_exact);
        }
        let input = spec(
            json!([{"name":"value", "in":"query", "allowEmptyValue":true,
            "schema":{"type":"string", "minLength":1}}]),
        );
        let stub = crate::import_from_string(&input.to_string())
            .unwrap()
            .remove(0);
        assert!(
            !stub.request.query_params["value"]
                .matches(Some(""))
                .is_exact
        );
    }
}
