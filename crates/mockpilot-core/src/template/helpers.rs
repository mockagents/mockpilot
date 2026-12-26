use handlebars::{
    Context, Handlebars, Helper, HelperResult, Output, RenderContext, RenderErrorReason,
};
use rand::Rng;

/// {{now}} - Returns current ISO 8601 timestamp
/// {{now format='%Y-%m-%d'}} - Custom format
pub struct NowHelper;

impl handlebars::HelperDef for NowHelper {
    fn call<'reg: 'rc, 'rc>(
        &self,
        h: &Helper<'rc>,
        _r: &'reg Handlebars<'reg>,
        _ctx: &'rc Context,
        _rc: &mut RenderContext<'reg, 'rc>,
        out: &mut dyn Output,
    ) -> HelperResult {
        let format = h
            .hash_get("format")
            .and_then(|v| v.value().as_str().map(|s| s.to_string()));

        let now = chrono::Utc::now();
        let formatted = match format {
            Some(fmt) => now.format(&fmt).to_string(),
            None => now.to_rfc3339(),
        };
        out.write(&formatted)?;
        Ok(())
    }
}

/// {{randomValue length=10 type='ALPHANUMERIC'}}
/// Types: ALPHANUMERIC, ALPHABETIC, NUMERIC, UUID, HEX
pub struct RandomValueHelper;

impl handlebars::HelperDef for RandomValueHelper {
    fn call<'reg: 'rc, 'rc>(
        &self,
        h: &Helper<'rc>,
        _r: &'reg Handlebars<'reg>,
        _ctx: &'rc Context,
        _rc: &mut RenderContext<'reg, 'rc>,
        out: &mut dyn Output,
    ) -> HelperResult {
        let length = h
            .hash_get("length")
            .and_then(|v| v.value().as_u64())
            .unwrap_or(10) as usize;

        let value_type = h
            .hash_get("type")
            .and_then(|v| v.value().as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "ALPHANUMERIC".to_string());

        let result = match value_type.to_uppercase().as_str() {
            "UUID" => uuid::Uuid::new_v4().to_string(),
            "NUMERIC" => {
                let mut rng = rand::rng();
                (0..length)
                    .map(|_| char::from(b'0' + rng.random_range(0..10)))
                    .collect()
            }
            "ALPHABETIC" => {
                let mut rng = rand::rng();
                (0..length)
                    .map(|_| {
                        let idx = rng.random_range(0..52);
                        if idx < 26 {
                            char::from(b'a' + idx)
                        } else {
                            char::from(b'A' + idx - 26)
                        }
                    })
                    .collect()
            }
            "HEX" => {
                let mut rng = rand::rng();
                (0..length)
                    .map(|_| {
                        let idx = rng.random_range(0..16u8);
                        format!("{:x}", idx)
                    })
                    .collect::<Vec<_>>()
                    .join("")
            }
            _ => {
                // ALPHANUMERIC
                let mut rng = rand::rng();
                const CHARS: &[u8] =
                    b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
                (0..length)
                    .map(|_| {
                        let idx = rng.random_range(0..CHARS.len());
                        char::from(CHARS[idx])
                    })
                    .collect()
            }
        };

        out.write(&result)?;
        Ok(())
    }
}

/// {{faker 'name'}} - Generate realistic fake data
/// Supported types: name, firstName, lastName, email, phone, address,
/// city, country, company, uuid, ipv4, ipv6, url, username, paragraph,
/// sentence, word, number, boolean, date
pub struct FakerHelper;

impl handlebars::HelperDef for FakerHelper {
    fn call<'reg: 'rc, 'rc>(
        &self,
        h: &Helper<'rc>,
        _r: &'reg Handlebars<'reg>,
        _ctx: &'rc Context,
        _rc: &mut RenderContext<'reg, 'rc>,
        out: &mut dyn Output,
    ) -> HelperResult {
        let faker_type = h
            .param(0)
            .and_then(|p| p.value().as_str())
            .unwrap_or("name");

        let result = generate_fake_data(faker_type);
        out.write(&result)?;
        Ok(())
    }
}

/// {{jsonPath request.body '$.field'}} - Extract value from JSON using JSONPath
pub struct JsonPathHelper;

impl handlebars::HelperDef for JsonPathHelper {
    fn call<'reg: 'rc, 'rc>(
        &self,
        h: &Helper<'rc>,
        _r: &'reg Handlebars<'reg>,
        _ctx: &'rc Context,
        _rc: &mut RenderContext<'reg, 'rc>,
        out: &mut dyn Output,
    ) -> HelperResult {
        let json_str = h
            .param(0)
            .map(|p| p.value().clone())
            .unwrap_or(serde_json::Value::Null);

        let path = h.param(1).and_then(|p| p.value().as_str()).unwrap_or("$");

        // Parse the JSON value
        let json_value = if let Some(s) = json_str.as_str() {
            serde_json::from_str(s).unwrap_or(json_str)
        } else {
            json_str
        };

        use jsonpath_rust::JsonPath as _;
        match json_value.query(path) {
            Ok(results) => {
                if let Some(first) = results.first() {
                    match first {
                        serde_json::Value::String(s) => out.write(s)?,
                        other => out.write(&other.to_string())?,
                    }
                }
            }
            Err(_) => {
                return Err(RenderErrorReason::Other(format!("Invalid JSONPath: {}", path)).into());
            }
        }
        Ok(())
    }
}

/// {{math 10 '+' 5}} - Basic arithmetic
/// Operators: +, -, *, /, %
pub struct MathHelper;

impl handlebars::HelperDef for MathHelper {
    fn call<'reg: 'rc, 'rc>(
        &self,
        h: &Helper<'rc>,
        _r: &'reg Handlebars<'reg>,
        _ctx: &'rc Context,
        _rc: &mut RenderContext<'reg, 'rc>,
        out: &mut dyn Output,
    ) -> HelperResult {
        let left = h.param(0).and_then(|p| p.value().as_f64()).unwrap_or(0.0);
        let op = h.param(1).and_then(|p| p.value().as_str()).unwrap_or("+");
        let right = h.param(2).and_then(|p| p.value().as_f64()).unwrap_or(0.0);

        let result = match op {
            "+" => left + right,
            "-" => left - right,
            "*" => left * right,
            "/" => {
                if right != 0.0 {
                    left / right
                } else {
                    0.0
                }
            }
            "%" => {
                if right != 0.0 {
                    left % right
                } else {
                    0.0
                }
            }
            _ => {
                return Err(
                    RenderErrorReason::Other(format!("Unknown math operator: {}", op)).into(),
                )
            }
        };

        // Print as integer if it's a whole number
        if result == result.trunc() {
            out.write(&format!("{}", result as i64))?;
        } else {
            out.write(&format!("{}", result))?;
        }
        Ok(())
    }
}

/// {{trim value}} - Trim whitespace
pub struct TrimHelper;

impl handlebars::HelperDef for TrimHelper {
    fn call<'reg: 'rc, 'rc>(
        &self,
        h: &Helper<'rc>,
        _r: &'reg Handlebars<'reg>,
        _ctx: &'rc Context,
        _rc: &mut RenderContext<'reg, 'rc>,
        out: &mut dyn Output,
    ) -> HelperResult {
        if let Some(param) = h.param(0) {
            if let Some(s) = param.value().as_str() {
                out.write(s.trim())?;
            }
        }
        Ok(())
    }
}

/// {{base64 value}} - Base64 encode
pub struct Base64Helper;

impl handlebars::HelperDef for Base64Helper {
    fn call<'reg: 'rc, 'rc>(
        &self,
        h: &Helper<'rc>,
        _r: &'reg Handlebars<'reg>,
        _ctx: &'rc Context,
        _rc: &mut RenderContext<'reg, 'rc>,
        out: &mut dyn Output,
    ) -> HelperResult {
        if let Some(param) = h.param(0) {
            if let Some(s) = param.value().as_str() {
                use std::io::Write;
                let mut buf = Vec::new();
                {
                    let mut encoder = Base64Writer::new(&mut buf);
                    encoder.write_all(s.as_bytes()).ok();
                }
                out.write(&String::from_utf8_lossy(&buf))?;
            }
        }
        Ok(())
    }
}

/// Simple base64 encoder (no external dep needed)
struct Base64Writer<'a> {
    output: &'a mut Vec<u8>,
}

impl<'a> Base64Writer<'a> {
    fn new(output: &'a mut Vec<u8>) -> Self {
        Self { output }
    }
}

impl std::io::Write for Base64Writer<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let len = buf.len();
        let mut i = 0;
        while i + 2 < len {
            let n = ((buf[i] as u32) << 16) | ((buf[i + 1] as u32) << 8) | (buf[i + 2] as u32);
            self.output.push(TABLE[((n >> 18) & 0x3F) as usize]);
            self.output.push(TABLE[((n >> 12) & 0x3F) as usize]);
            self.output.push(TABLE[((n >> 6) & 0x3F) as usize]);
            self.output.push(TABLE[(n & 0x3F) as usize]);
            i += 3;
        }
        let rem = len - i;
        if rem == 2 {
            let n = ((buf[i] as u32) << 16) | ((buf[i + 1] as u32) << 8);
            self.output.push(TABLE[((n >> 18) & 0x3F) as usize]);
            self.output.push(TABLE[((n >> 12) & 0x3F) as usize]);
            self.output.push(TABLE[((n >> 6) & 0x3F) as usize]);
            self.output.push(b'=');
        } else if rem == 1 {
            let n = (buf[i] as u32) << 16;
            self.output.push(TABLE[((n >> 18) & 0x3F) as usize]);
            self.output.push(TABLE[((n >> 12) & 0x3F) as usize]);
            self.output.push(b'=');
            self.output.push(b'=');
        }
        Ok(len)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// {{urlEncode value}} - URL encode a string
pub struct UrlEncodeHelper;

impl handlebars::HelperDef for UrlEncodeHelper {
    fn call<'reg: 'rc, 'rc>(
        &self,
        h: &Helper<'rc>,
        _r: &'reg Handlebars<'reg>,
        _ctx: &'rc Context,
        _rc: &mut RenderContext<'reg, 'rc>,
        out: &mut dyn Output,
    ) -> HelperResult {
        if let Some(param) = h.param(0) {
            if let Some(s) = param.value().as_str() {
                let encoded: String = s
                    .chars()
                    .map(|c| match c {
                        'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
                        ' ' => "+".to_string(),
                        _ => format!("%{:02X}", c as u32),
                    })
                    .collect();
                out.write(&encoded)?;
            }
        }
        Ok(())
    }
}

/// {{size collection}} - Returns the size of an array or object
pub struct SizeHelper;

impl handlebars::HelperDef for SizeHelper {
    fn call<'reg: 'rc, 'rc>(
        &self,
        h: &Helper<'rc>,
        _r: &'reg Handlebars<'reg>,
        _ctx: &'rc Context,
        _rc: &mut RenderContext<'reg, 'rc>,
        out: &mut dyn Output,
    ) -> HelperResult {
        if let Some(param) = h.param(0) {
            let size = match param.value() {
                serde_json::Value::Array(arr) => arr.len(),
                serde_json::Value::Object(obj) => obj.len(),
                serde_json::Value::String(s) => s.len(),
                _ => 0,
            };
            out.write(&size.to_string())?;
        }
        Ok(())
    }
}

/// Generate fake data based on the given type string.
fn generate_fake_data(faker_type: &str) -> String {
    use fake::faker::address::en::*;
    use fake::faker::company::en::*;
    use fake::faker::internet::en::*;
    use fake::faker::lorem::en::*;
    use fake::faker::name::en::*;
    use fake::faker::phone_number::en::*;
    use fake::Fake;

    match faker_type.to_lowercase().as_str() {
        "name" => Name().fake(),
        "firstname" | "first_name" => FirstName().fake(),
        "lastname" | "last_name" => LastName().fake(),
        "email" => SafeEmail().fake(),
        "phone" => PhoneNumber().fake(),
        "address" => {
            let street: String = StreetName().fake();
            let building: String = BuildingNumber().fake();
            let city: String = CityName().fake();
            let state: String = StateName().fake();
            format!("{} {}, {}, {}", building, street, city, state)
        }
        "city" => CityName().fake(),
        "state" => StateName().fake(),
        "country" => CountryName().fake(),
        "zipcode" | "zip" | "postcode" => ZipCode().fake(),
        "company" => CompanyName().fake(),
        "uuid" => uuid::Uuid::new_v4().to_string(),
        "ipv4" | "ip" => IPv4().fake(),
        "ipv6" => IPv6().fake(),
        "url" => {
            let suffix: String = DomainSuffix().fake();
            let word: String = Word().fake();
            format!("https://{}.{}", word, suffix)
        }
        "username" => Username().fake(),
        "paragraph" => {
            let sentences: Vec<String> = Sentences(3..5).fake();
            sentences.join(" ")
        }
        "sentence" => Sentence(5..10).fake(),
        "word" => Word().fake(),
        "number" => {
            let mut rng = rand::rng();
            rng.random_range(1..10000).to_string()
        }
        "boolean" | "bool" => {
            let mut rng = rand::rng();
            if rng.random_bool(0.5) {
                "true"
            } else {
                "false"
            }
            .to_string()
        }
        "date" => chrono::Utc::now().format("%Y-%m-%d").to_string(),
        "datetime" => chrono::Utc::now().to_rfc3339(),
        _ => format!("[unknown faker type: {}]", faker_type),
    }
}

#[cfg(test)]
mod tests {
    use crate::template::engine::{RequestContext, TemplateContext, TemplateEngine};
    use std::collections::HashMap;

    fn engine() -> TemplateEngine {
        TemplateEngine::new()
    }

    fn empty_context() -> TemplateContext {
        TemplateContext {
            request: RequestContext {
                url: "/test".to_string(),
                path: "/test".to_string(),
                method: "GET".to_string(),
                headers: HashMap::new(),
                query: HashMap::new(),
                body: None,
                body_json: None,
            },
        }
    }

    // --- now helper ---

    #[test]
    fn test_now_default_format() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{now}}", &ctx).unwrap();
        assert!(!result.is_empty());
        assert!(
            result.contains("T"),
            "ISO 8601 should contain 'T', got: {}",
            result
        );
    }

    #[test]
    fn test_now_custom_format() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{now format='%Y-%m-%d'}}", &ctx).unwrap();
        assert_eq!(
            result.len(),
            10,
            "Expected YYYY-MM-DD (10 chars), got: {}",
            result
        );
        assert!(
            result.contains('-'),
            "Expected dashes in date, got: {}",
            result
        );
    }

    // --- randomValue helper ---

    #[test]
    fn test_random_value_default() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{randomValue}}", &ctx).unwrap();
        assert_eq!(
            result.len(),
            10,
            "Default randomValue should be 10 chars, got: {}",
            result
        );
    }

    #[test]
    fn test_random_value_numeric() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng
            .render("{{randomValue length=8 type='NUMERIC'}}", &ctx)
            .unwrap();
        assert_eq!(result.len(), 8, "Expected 8 chars, got: {}", result);
        assert!(
            result.chars().all(|c| c.is_ascii_digit()),
            "Expected all digits, got: {}",
            result
        );
    }

    #[test]
    fn test_random_value_uuid() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{randomValue type='UUID'}}", &ctx).unwrap();
        assert_eq!(result.len(), 36, "UUID should be 36 chars, got: {}", result);
        assert!(
            result.contains('-'),
            "UUID should contain dashes, got: {}",
            result
        );
    }

    // --- faker helper ---

    #[test]
    fn test_faker_uuid() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{faker 'uuid'}}", &ctx).unwrap();
        assert_eq!(result.len(), 36, "UUID should be 36 chars, got: {}", result);
        assert!(
            result.contains('-'),
            "UUID should contain dashes, got: {}",
            result
        );
    }

    #[test]
    fn test_faker_unknown_type() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{faker 'nonexistent'}}", &ctx).unwrap();
        assert!(
            result.contains("[unknown faker type:"),
            "Expected unknown faker message, got: {}",
            result
        );
    }

    // --- jsonPath helper ---

    #[test]
    fn test_json_path_extraction() {
        let eng = engine();
        let mut ctx = empty_context();
        ctx.request.body_json = Some(serde_json::json!({"name": "John", "age": 30}));
        let result = eng
            .render("{{jsonPath request.bodyJson '$.name'}}", &ctx)
            .unwrap();
        assert_eq!(result, "John");
    }

    #[test]
    fn test_json_path_nested() {
        let eng = engine();
        let mut ctx = empty_context();
        ctx.request.body_json = Some(serde_json::json!({"user": {"name": "Alice"}}));
        let result = eng
            .render("{{jsonPath request.bodyJson '$.user.name'}}", &ctx)
            .unwrap();
        assert_eq!(result, "Alice");
    }

    // --- math helper ---

    #[test]
    fn test_math_addition() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{math 10 '+' 5}}", &ctx).unwrap();
        assert_eq!(result, "15");
    }

    #[test]
    fn test_math_multiplication() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{math 3 '*' 7}}", &ctx).unwrap();
        assert_eq!(result, "21");
    }

    #[test]
    fn test_math_divide_by_zero() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{math 10 '/' 0}}", &ctx).unwrap();
        assert_eq!(result, "0");
    }

    // --- trim helper ---

    #[test]
    fn test_trim_whitespace() {
        let eng = engine();
        let mut ctx = empty_context();
        ctx.request.body = Some("  hello  ".to_string());
        let result = eng.render("{{trim request.body}}", &ctx).unwrap();
        assert_eq!(result, "hello");
    }

    // --- base64 helper ---

    #[test]
    fn test_base64_encode() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{base64 \"hello\"}}", &ctx).unwrap();
        assert_eq!(result, "aGVsbG8=");
    }

    // --- urlEncode helper ---

    #[test]
    fn test_url_encode() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{urlEncode \"hello world\"}}", &ctx).unwrap();
        assert_eq!(result, "hello+world");
    }

    // --- size helper ---

    #[test]
    fn test_size_empty_headers() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{size request.headers}}", &ctx).unwrap();
        assert_eq!(result, "0");
    }

    #[test]
    fn test_missing_context_field() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{request.nonexistent}}", &ctx).unwrap();
        assert_eq!(result, "", "Missing field should render as empty string");
    }

    #[test]
    fn test_invalid_template_syntax() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{unclosed", &ctx);
        assert!(
            result.is_err(),
            "Unclosed template tag should return an error"
        );
    }

    #[test]
    fn test_math_with_floats() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{math 10.5 '+' 2.3}}", &ctx).unwrap();
        assert_eq!(result, "12.8");
    }

    #[test]
    fn test_math_modulo() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{math 10 '%' 3}}", &ctx).unwrap();
        assert_eq!(result, "1");
    }

    #[test]
    fn test_faker_various_types() {
        let eng = engine();
        let ctx = empty_context();

        let email = eng.render("{{faker 'email'}}", &ctx).unwrap();
        assert!(
            email.contains("@"),
            "Email should contain '@', got: {}",
            email
        );

        let boolean = eng.render("{{faker 'boolean'}}", &ctx).unwrap();
        assert!(
            boolean == "true" || boolean == "false",
            "Boolean should be 'true' or 'false', got: {}",
            boolean
        );
    }

    #[test]
    fn test_url_encode_special_chars() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{urlEncode \"a&b=c?d\"}}", &ctx).unwrap();
        assert!(
            result.contains("%26"),
            "& should be encoded, got: {}",
            result
        );
        assert!(
            result.contains("%3D"),
            "= should be encoded, got: {}",
            result
        );
        assert!(
            result.contains("%3F"),
            "? should be encoded, got: {}",
            result
        );
        assert_eq!(result, "a%26b%3Dc%3Fd");
    }

    #[test]
    fn test_base64_empty_string() {
        let eng = engine();
        let ctx = empty_context();
        let result = eng.render("{{base64 \"\"}}", &ctx).unwrap();
        assert_eq!(result, "", "Base64 of empty string should be empty");
    }

    #[test]
    fn test_size_with_array_context() {
        let eng = engine();
        let mut ctx = empty_context();
        ctx.request.body_json = Some(serde_json::json!([1, 2, 3, 4, 5]));
        let result = eng.render("{{size request.bodyJson}}", &ctx).unwrap();
        assert_eq!(
            result, "5",
            "Array of 5 elements should have size 5, got: {}",
            result
        );
    }
}
