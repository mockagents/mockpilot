use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::MatchResult;

/// Process-wide cache of compiled regexes, keyed by pattern string.
///
/// `Regex::new` is expensive (parse + automaton construction). Without this,
/// every request recompiled every `Matches`/`NotMatches` pattern on every
/// candidate stub. Stub patterns are a bounded set, so the cache stays small.
fn regex_cache() -> &'static Mutex<HashMap<String, Arc<Regex>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Regex>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Compile `pattern`, returning a cached `Arc<Regex>` so each distinct pattern
/// is compiled at most once for the lifetime of the process.
pub(crate) fn cached_regex(pattern: &str) -> Result<Arc<Regex>, regex::Error> {
    // Recover from a poisoned mutex (a panic in another thread) instead of
    // cascading the panic to every caller — MP-037. A single lock acquisition
    // also closes the compile-twice race from the old check-then-insert — MP-022.
    let mut cache = regex_cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(re) = cache.get(pattern) {
        return Ok(re.clone());
    }
    let re = Arc::new(Regex::new(pattern)?);
    cache.insert(pattern.to_string(), re.clone());
    Ok(re)
}

/// Unified pattern matching — replaces WireMock's 30+ separate pattern classes
/// with a single enum. Each variant handles its own matching logic.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
pub enum StringPattern {
    EqualTo(String),
    EqualToIgnoreCase(String),
    Contains(String),
    NotContains(String),
    Matches(String),
    NotMatches(String),
    Absent,
    Present,

    // JSON matching
    EqualToJson {
        json: serde_json::Value,
        #[serde(default)]
        ignore_extra_elements: bool,
        #[serde(default)]
        ignore_array_order: bool,
    },
    MatchesJsonPath(String),
    MatchesJsonSchema(serde_json::Value),

    // XML matching
    EqualToXml(String),
    MatchesXPath {
        expression: String,
        #[serde(default)]
        namespaces: HashMap<String, String>,
    },

    // Date/time matching
    Before(String),
    After(String),
    EqualToDateTime(String),

    // Logical combinators — a key advantage over WireMock
    And(Vec<StringPattern>),
    Or(Vec<StringPattern>),
    Not(Box<StringPattern>),
}

impl StringPattern {
    /// Returns the name of the first not-yet-implemented variant within this
    /// pattern (recursing through And/Or/Not), or `None` if every variant is
    /// supported by `match_value`. Used to reject stubs at creation time rather
    /// than silently never matching at runtime.
    pub fn first_unsupported(&self) -> Option<&'static str> {
        match self {
            StringPattern::EqualToXml(_) => Some("EqualToXml"),
            StringPattern::MatchesXPath { .. } => Some("MatchesXPath"),
            StringPattern::Before(_) => Some("Before"),
            StringPattern::After(_) => Some("After"),
            StringPattern::EqualToDateTime(_) => Some("EqualToDateTime"),
            StringPattern::MatchesJsonSchema(_) => Some("MatchesJsonSchema"),
            StringPattern::And(patterns) | StringPattern::Or(patterns) => {
                patterns.iter().find_map(|p| p.first_unsupported())
            }
            StringPattern::Not(pattern) => pattern.first_unsupported(),
            _ => None,
        }
    }

    /// Match this pattern against an optional string value.
    /// Returns a MatchResult with distance and explanation.
    pub fn matches(&self, value: Option<&str>) -> MatchResult {
        match self {
            StringPattern::And(patterns) => {
                for pattern in patterns {
                    let result = pattern.matches(value);
                    if !result.is_exact {
                        return result;
                    }
                }
                MatchResult::exact()
            }
            StringPattern::Or(patterns) => {
                for pattern in patterns {
                    let result = pattern.matches(value);
                    if result.is_exact {
                        return result;
                    }
                }
                MatchResult::no_match("None of the OR patterns matched")
            }
            StringPattern::Not(pattern) => {
                if pattern.matches(value).is_exact {
                    MatchResult::no_match("NOT pattern: inner pattern matched when it shouldn't")
                } else {
                    MatchResult::exact()
                }
            }
            StringPattern::Absent => {
                if value.is_none() {
                    MatchResult::exact_with_explanation("Value is absent as expected")
                } else {
                    MatchResult::no_match("Expected absent but value was present")
                }
            }

            StringPattern::Present => {
                if value.is_some() {
                    MatchResult::exact_with_explanation("Value is present as expected")
                } else {
                    MatchResult::no_match("Expected present but value was absent")
                }
            }

            _ => {
                let Some(val) = value else {
                    return MatchResult::no_match("Value is absent");
                };
                self.match_value(val)
            }
        }
    }

    fn match_value(&self, value: &str) -> MatchResult {
        match self {
            StringPattern::EqualTo(expected) => {
                if value == expected {
                    MatchResult::exact()
                } else {
                    let distance = normalized_levenshtein(value, expected);
                    MatchResult::partial(
                        distance,
                        format!("Expected '{}' but got '{}'", expected, value),
                    )
                }
            }

            StringPattern::EqualToIgnoreCase(expected) => {
                if value.eq_ignore_ascii_case(expected) {
                    MatchResult::exact()
                } else {
                    let distance =
                        normalized_levenshtein(&value.to_lowercase(), &expected.to_lowercase());
                    MatchResult::partial(
                        distance,
                        format!(
                            "Expected '{}' (case-insensitive) but got '{}'",
                            expected, value
                        ),
                    )
                }
            }

            StringPattern::Contains(substring) => {
                if value.contains(substring.as_str()) {
                    MatchResult::exact()
                } else {
                    MatchResult::no_match(format!(
                        "Expected to contain '{}' but was '{}'",
                        substring, value
                    ))
                }
            }

            StringPattern::NotContains(substring) => {
                if !value.contains(substring.as_str()) {
                    MatchResult::exact()
                } else {
                    MatchResult::no_match(format!(
                        "Expected not to contain '{}' but it was found",
                        substring
                    ))
                }
            }

            StringPattern::Matches(pattern) => match cached_regex(pattern) {
                Ok(re) => {
                    if re.is_match(value) {
                        MatchResult::exact()
                    } else {
                        MatchResult::no_match(format!(
                            "Expected to match regex '{}' but was '{}'",
                            pattern, value
                        ))
                    }
                }
                Err(e) => MatchResult::no_match(format!("Invalid regex '{}': {}", pattern, e)),
            },

            StringPattern::NotMatches(pattern) => match cached_regex(pattern) {
                Ok(re) => {
                    if !re.is_match(value) {
                        MatchResult::exact()
                    } else {
                        MatchResult::no_match(format!(
                            "Expected not to match regex '{}' but it matched",
                            pattern
                        ))
                    }
                }
                Err(e) => MatchResult::no_match(format!("Invalid regex '{}': {}", pattern, e)),
            },

            StringPattern::EqualToJson {
                json,
                ignore_extra_elements,
                ignore_array_order,
            } => match serde_json::from_str::<serde_json::Value>(value) {
                Ok(parsed) => {
                    if json_equal(&parsed, json, *ignore_extra_elements, *ignore_array_order) {
                        MatchResult::exact()
                    } else {
                        MatchResult::no_match("JSON bodies are not equal")
                    }
                }
                Err(_) => MatchResult::no_match("Value is not valid JSON"),
            },

            StringPattern::MatchesJsonPath(path) => {
                match serde_json::from_str::<serde_json::Value>(value) {
                    Ok(parsed) => {
                        use jsonpath_rust::JsonPath as _;
                        match parsed.query(path) {
                            Ok(results) if !results.is_empty() => MatchResult::exact(),
                            Ok(_) => MatchResult::no_match(format!(
                                "JSONPath '{}' did not match any elements",
                                path
                            )),
                            Err(_) => MatchResult::no_match(format!(
                                "Invalid JSONPath expression: '{}'",
                                path
                            )),
                        }
                    }
                    Err(_) => MatchResult::no_match("Value is not valid JSON"),
                }
            }

            // Patterns handled in the outer matches() method
            StringPattern::Absent
            | StringPattern::Present
            | StringPattern::And(_)
            | StringPattern::Or(_)
            | StringPattern::Not(_) => unreachable!(),

            // TODO: implement remaining patterns
            _ => MatchResult::no_match("Pattern type not yet implemented"),
        }
    }
}

/// Simple normalized Levenshtein distance for near-miss reporting.
/// Returns 0.0 for identical strings, 1.0 for completely different.
fn normalized_levenshtein(a: &str, b: &str) -> f64 {
    if a == b {
        return 0.0;
    }
    let max_len = a.len().max(b.len());
    if max_len == 0 {
        return 0.0;
    }

    // Equal prefixes and suffixes cannot change unit-cost edit distance.
    // Remove them before the quadratic DP so a small edit in a large body
    // does not require comparing every byte in the shared surrounding text.
    // Keep byte slices (and the original byte-length denominator) to preserve
    // the existing distance semantics, including for UTF-8 strings.
    let prefix_len = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
    let a_bytes = &a.as_bytes()[prefix_len..];
    let b_bytes = &b.as_bytes()[prefix_len..];
    let suffix_len = a_bytes
        .iter()
        .rev()
        .zip(b_bytes.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let a_bytes = &a_bytes[..a_bytes.len() - suffix_len];
    let b_bytes = &b_bytes[..b_bytes.len() - suffix_len];

    // Edit distance is symmetric. Allocate rows for the shorter remainder.
    let (a_bytes, b_bytes) = if a_bytes.len() >= b_bytes.len() {
        (a_bytes, b_bytes)
    } else {
        (b_bytes, a_bytes)
    };
    if b_bytes.is_empty() {
        return a_bytes.len() as f64 / max_len as f64;
    }
    let mut prev = (0..=b_bytes.len()).collect::<Vec<_>>();
    let mut curr = vec![0; b_bytes.len() + 1];

    for i in 1..=a_bytes.len() {
        curr[0] = i;
        for j in 1..=b_bytes.len() {
            let cost = if a_bytes[i - 1] == b_bytes[j - 1] {
                0
            } else {
                1
            };
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    prev[b_bytes.len()] as f64 / max_len as f64
}

/// Compare two JSON values with optional flexibility.
fn json_equal(
    actual: &serde_json::Value,
    expected: &serde_json::Value,
    ignore_extra: bool,
    ignore_order: bool,
) -> bool {
    use serde_json::Value;

    match (actual, expected) {
        (Value::Object(a), Value::Object(e)) => {
            // All expected keys must be present and match
            for (key, exp_val) in e {
                match a.get(key) {
                    Some(act_val) => {
                        if !json_equal(act_val, exp_val, ignore_extra, ignore_order) {
                            return false;
                        }
                    }
                    None => return false,
                }
            }
            // If not ignoring extra, actual must not have extra keys
            if !ignore_extra && a.len() != e.len() {
                return false;
            }
            true
        }
        (Value::Array(a), Value::Array(e)) => {
            if a.len() != e.len() {
                return false;
            }
            if ignore_order {
                // Maximum bipartite matching between actual[i] and expected[j]
                // (edge iff json_equal). A perfect matching means the arrays are
                // equal up to ordering. Greedy first-match (the previous impl)
                // is wrong: an early item can greedily consume an expected that a
                // later item is the only match for. Use augmenting paths (MP-004).
                #[allow(clippy::too_many_arguments)]
                fn try_augment(
                    ai: usize,
                    a: &[serde_json::Value],
                    e: &[serde_json::Value],
                    ignore_extra: bool,
                    ignore_order: bool,
                    match_exp: &mut [Option<usize>],
                    visited: &mut [bool],
                ) -> bool {
                    for ej in 0..e.len() {
                        if visited[ej] {
                            continue;
                        }
                        if json_equal(&a[ai], &e[ej], ignore_extra, ignore_order) {
                            visited[ej] = true;
                            if match_exp[ej].is_none()
                                || try_augment(
                                    match_exp[ej].unwrap(),
                                    a,
                                    e,
                                    ignore_extra,
                                    ignore_order,
                                    match_exp,
                                    visited,
                                )
                            {
                                match_exp[ej] = Some(ai);
                                return true;
                            }
                        }
                    }
                    false
                }

                let mut match_exp: Vec<Option<usize>> = vec![None; e.len()];
                let mut matched_count = 0;
                for ai in 0..a.len() {
                    let mut visited = vec![false; e.len()];
                    if try_augment(
                        ai,
                        a,
                        e,
                        ignore_extra,
                        ignore_order,
                        &mut match_exp,
                        &mut visited,
                    ) {
                        matched_count += 1;
                    }
                }
                matched_count == a.len()
            } else {
                a.iter()
                    .zip(e.iter())
                    .all(|(a, e)| json_equal(a, e, ignore_extra, ignore_order))
            }
        }
        _ => actual == expected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_combinators_evaluate_absent_values() {
        let optional = StringPattern::Or(vec![
            StringPattern::Absent,
            StringPattern::EqualTo("yes".into()),
        ]);
        let not_present = StringPattern::Not(Box::new(StringPattern::Present));
        let absent_and_not_present =
            StringPattern::And(vec![StringPattern::Absent, not_present.clone()]);
        for (value, optional_expected, absent_expected) in [
            (None, true, true),
            (Some("yes"), true, false),
            (Some("no"), false, false),
            (Some(""), false, false),
        ] {
            assert_eq!(optional.matches(value).is_exact, optional_expected);
            assert_eq!(not_present.matches(value).is_exact, absent_expected);
            assert_eq!(
                absent_and_not_present.matches(value).is_exact,
                absent_expected
            );
        }
        assert!(StringPattern::And(vec![]).matches(None).is_exact);
        assert!(!StringPattern::Or(vec![]).matches(None).is_exact);
        assert!(
            StringPattern::Not(Box::new(optional))
                .matches(Some("no"))
                .is_exact
        );
    }

    #[test]
    fn first_unsupported_detects_unimplemented_variants() {
        // Supported variants -> None.
        assert!(StringPattern::EqualTo("x".into())
            .first_unsupported()
            .is_none());
        assert!(StringPattern::Matches(".*".into())
            .first_unsupported()
            .is_none());

        // Unimplemented variants -> their name.
        assert_eq!(
            StringPattern::EqualToXml("<a/>".into()).first_unsupported(),
            Some("EqualToXml")
        );
        assert_eq!(
            StringPattern::Before("2020".into()).first_unsupported(),
            Some("Before")
        );

        // Detected through combinators.
        let nested = StringPattern::And(vec![
            StringPattern::EqualTo("ok".into()),
            StringPattern::Not(Box::new(StringPattern::EqualToDateTime("now".into()))),
        ]);
        assert_eq!(nested.first_unsupported(), Some("EqualToDateTime"));
    }

    #[test]
    fn equal_to_matches_exact() {
        let pattern = StringPattern::EqualTo("hello".to_string());
        assert!(pattern.matches(Some("hello")).is_exact);
        assert!(!pattern.matches(Some("world")).is_exact);
    }

    #[test]
    fn equal_to_ignore_case() {
        let pattern = StringPattern::EqualToIgnoreCase("Hello".to_string());
        assert!(pattern.matches(Some("hello")).is_exact);
        assert!(pattern.matches(Some("HELLO")).is_exact);
        assert!(!pattern.matches(Some("world")).is_exact);
    }

    #[test]
    fn contains_matches() {
        let pattern = StringPattern::Contains("world".to_string());
        assert!(pattern.matches(Some("hello world")).is_exact);
        assert!(!pattern.matches(Some("hello")).is_exact);
    }

    #[test]
    fn regex_matches() {
        let pattern = StringPattern::Matches(r"^/api/v\d+/users$".to_string());
        assert!(pattern.matches(Some("/api/v1/users")).is_exact);
        assert!(pattern.matches(Some("/api/v2/users")).is_exact);
        assert!(!pattern.matches(Some("/api/users")).is_exact);
    }

    #[test]
    fn absent_matches() {
        let pattern = StringPattern::Absent;
        assert!(pattern.matches(None).is_exact);
        assert!(!pattern.matches(Some("value")).is_exact);
    }

    #[test]
    fn and_combinator() {
        let pattern = StringPattern::And(vec![
            StringPattern::Contains("hello".to_string()),
            StringPattern::Contains("world".to_string()),
        ]);
        assert!(pattern.matches(Some("hello world")).is_exact);
        assert!(!pattern.matches(Some("hello")).is_exact);
    }

    #[test]
    fn or_combinator() {
        let pattern = StringPattern::Or(vec![
            StringPattern::EqualTo("hello".to_string()),
            StringPattern::EqualTo("world".to_string()),
        ]);
        assert!(pattern.matches(Some("hello")).is_exact);
        assert!(pattern.matches(Some("world")).is_exact);
        assert!(!pattern.matches(Some("other")).is_exact);
    }

    #[test]
    fn not_combinator() {
        let pattern = StringPattern::Not(Box::new(StringPattern::Contains("error".to_string())));
        assert!(pattern.matches(Some("success")).is_exact);
        assert!(!pattern.matches(Some("error occurred")).is_exact);
    }

    #[test]
    fn json_equal_ignore_order_uses_bipartite_matching() {
        // actual[0]={"x":1} matches both expected; actual[1]={"y":2} matches
        // only expected[0]={}. Greedy (old impl) lets actual[0] take {} and then
        // fails actual[1]; correct bipartite matching pairs them the other way.
        let actual = serde_json::json!([{"x": 1}, {"y": 2}]);
        let expected = serde_json::json!([{}, {"x": 1}]);
        assert!(json_equal(&actual, &expected, true, true));

        // A genuinely non-matching pair still fails.
        let actual2 = serde_json::json!([{"x": 1}, {"x": 2}]);
        let expected2 = serde_json::json!([{"x": 1}, {"x": 3}]);
        assert!(!json_equal(&actual2, &expected2, false, true));
    }

    #[test]
    fn json_equal_to() {
        let pattern = StringPattern::EqualToJson {
            json: serde_json::json!({"name": "John", "age": 30}),
            ignore_extra_elements: false,
            ignore_array_order: false,
        };
        assert!(
            pattern
                .matches(Some(r#"{"name":"John","age":30}"#))
                .is_exact
        );
        assert!(
            !pattern
                .matches(Some(r#"{"name":"John","age":31}"#))
                .is_exact
        );
    }

    #[test]
    fn json_equal_ignore_extra() {
        let pattern = StringPattern::EqualToJson {
            json: serde_json::json!({"name": "John"}),
            ignore_extra_elements: true,
            ignore_array_order: false,
        };
        assert!(
            pattern
                .matches(Some(r#"{"name":"John","age":30}"#))
                .is_exact
        );
    }

    #[test]
    fn json_path_matches() {
        let pattern = StringPattern::MatchesJsonPath("$.store.book[0].title".to_string());
        let json = r#"{"store":{"book":[{"title":"Moby Dick"}]}}"#;
        assert!(pattern.matches(Some(json)).is_exact);
    }

    #[test]
    fn and_combinator_all_must_match() {
        let pattern = StringPattern::And(vec![
            StringPattern::Contains("hello".to_string()),
            StringPattern::Contains("world".to_string()),
            StringPattern::Contains("!".to_string()),
        ]);
        assert!(pattern.matches(Some("hello world!")).is_exact);
        assert!(!pattern.matches(Some("hello world")).is_exact);
        assert!(!pattern.matches(Some("hello there")).is_exact);
    }

    #[test]
    fn or_combinator_with_equal_to() {
        let pattern = StringPattern::Or(vec![
            StringPattern::EqualTo("yes".to_string()),
            StringPattern::EqualTo("true".to_string()),
        ]);
        assert!(pattern.matches(Some("yes")).is_exact);
        assert!(pattern.matches(Some("true")).is_exact);
        assert!(!pattern.matches(Some("no")).is_exact);
    }

    #[test]
    fn not_combinator_inverts_match() {
        let pattern = StringPattern::Not(Box::new(StringPattern::EqualTo("forbidden".to_string())));
        assert!(pattern.matches(Some("allowed")).is_exact);
        assert!(pattern.matches(Some("anything else")).is_exact);
        assert!(!pattern.matches(Some("forbidden")).is_exact);
    }

    #[test]
    fn nested_and_or_combinators() {
        // (Contains "api" AND Contains "v2") OR EqualTo "health"
        let pattern = StringPattern::Or(vec![
            StringPattern::And(vec![
                StringPattern::Contains("api".to_string()),
                StringPattern::Contains("v2".to_string()),
            ]),
            StringPattern::EqualTo("health".to_string()),
        ]);
        assert!(pattern.matches(Some("/api/v2/users")).is_exact);
        assert!(pattern.matches(Some("health")).is_exact);
        assert!(!pattern.matches(Some("/api/v1/users")).is_exact);
        assert!(!pattern.matches(Some("other")).is_exact);
    }

    #[test]
    fn near_miss_distance() {
        let pattern = StringPattern::EqualTo("/api/users".to_string());
        let result = pattern.matches(Some("/api/user"));
        assert!(!result.is_exact);
        assert!(result.distance < 0.5); // Close match
    }

    #[test]
    fn test_empty_string_exact_match() {
        let pattern = StringPattern::EqualTo("".to_string());
        assert!(pattern.matches(Some("")).is_exact);
        assert!(!pattern.matches(Some("notempty")).is_exact);
    }

    #[test]
    fn test_empty_string_contains() {
        let pattern = StringPattern::Contains("".to_string());
        assert!(pattern.matches(Some("anything")).is_exact);
        assert!(pattern.matches(Some("")).is_exact);
        assert!(pattern.matches(Some("hello world")).is_exact);
    }

    #[test]
    fn test_unicode_exact_match() {
        let pattern = StringPattern::EqualTo("🦀 Rust".to_string());
        assert!(pattern.matches(Some("🦀 Rust")).is_exact);
        assert!(!pattern.matches(Some("Rust")).is_exact);
    }

    #[test]
    fn test_unicode_contains() {
        let pattern = StringPattern::Contains("日本語".to_string());
        assert!(pattern.matches(Some("Hello 日本語 World")).is_exact);
        assert!(!pattern.matches(Some("Hello World")).is_exact);
    }

    #[test]
    fn test_very_long_string_match() {
        let long = "a".repeat(100_000);
        let pattern = StringPattern::EqualTo(long.clone());
        assert!(pattern.matches(Some(&long)).is_exact);
        let different = "a".repeat(99_999) + "b";
        let result = pattern.matches(Some(&different));
        assert!(!result.is_exact);
        assert_eq!(result.distance, 1.0 / 100_000.0);
    }

    #[test]
    fn normalized_distance_preserves_large_shared_affixes() {
        let prefix = "a".repeat(50_000);
        let suffix = "b".repeat(50_000);
        let original = format!("{prefix}x{suffix}");
        let substituted = format!("{prefix}y{suffix}");
        let inserted = format!("{prefix}xy{suffix}");
        let deleted = format!("{prefix}{suffix}");
        for (other, length) in [
            (&substituted, 100_001),
            (&inserted, 100_002),
            (&deleted, 100_001),
        ] {
            assert_eq!(
                normalized_levenshtein(&original, other),
                1.0 / length as f64
            );
            assert_eq!(
                normalized_levenshtein(other, &original),
                1.0 / length as f64
            );
        }
    }

    #[test]
    fn normalized_distance_matches_full_matrix_reference() {
        // An untrimmed full matrix checks that shared/repeated affixes and
        // partial UTF-8 byte prefixes keep the same distance as before.
        fn reference(a: &str, b: &str) -> f64 {
            let denominator = a.len().max(b.len());
            if denominator == 0 {
                return 0.0;
            }
            let mut matrix = vec![vec![0usize; b.len() + 1]; a.len() + 1];
            for (index, row) in matrix.iter_mut().enumerate() {
                row[0] = index;
            }
            for (index, cell) in matrix[0].iter_mut().enumerate() {
                *cell = index;
            }
            for (i, left) in a.bytes().enumerate() {
                for (j, right) in b.bytes().enumerate() {
                    matrix[i + 1][j + 1] = (matrix[i][j + 1] + 1)
                        .min(matrix[i + 1][j] + 1)
                        .min(matrix[i][j] + usize::from(left != right));
                }
            }
            matrix[a.len()][b.len()] as f64 / denominator as f64
        }

        let mut inputs = vec![String::new()];
        let mut level = vec![String::new()];
        for _ in 0..3 {
            let mut next = Vec::new();
            for prefix in &level {
                for character in ['a', 'b', '\u{e9}', '\u{ea}'] {
                    next.push(format!("{prefix}{character}"));
                }
            }
            inputs.extend(next.iter().cloned());
            level = next;
        }
        for left in &inputs {
            for right in &inputs {
                assert_eq!(
                    normalized_levenshtein(left, right),
                    reference(left, right),
                    "{left:?} vs {right:?}"
                );
            }
        }
    }

    #[test]
    fn test_regex_special_chars() {
        let pattern = StringPattern::Matches(r"\d{3}-\d{4}".to_string());
        assert!(pattern.matches(Some("123-4567")).is_exact);
        assert!(!pattern.matches(Some("abc-defg")).is_exact);
    }

    #[test]
    fn test_deeply_nested_combinators() {
        // 5 levels deep: Not(And(Or(And(Or(...),...), ...), ...))
        // Innermost: value must contain "a" OR contain "b"
        let level1 = StringPattern::Or(vec![
            StringPattern::Contains("a".to_string()),
            StringPattern::Contains("b".to_string()),
        ]);
        // Level 2: must match level1 AND contain a letter
        let level2 = StringPattern::And(vec![level1, StringPattern::Matches("[a-z]".to_string())]);
        // Level 3: level2 OR exact match "SPECIAL"
        let level3 = StringPattern::Or(vec![level2, StringPattern::EqualTo("SPECIAL".to_string())]);
        // Level 4: must match level3 AND not be empty (present check via Contains)
        let level4 = StringPattern::And(vec![
            level3,
            StringPattern::NotContains("FORBIDDEN".to_string()),
        ]);
        // Level 5: NOT level4 (inverts everything)
        let level5 = StringPattern::Not(Box::new(level4.clone()));

        // "abc" satisfies level4 (contains "a", is lowercase, not "FORBIDDEN")
        assert!(level4.matches(Some("abc")).is_exact);
        // so NOT level4 should fail for "abc"
        assert!(!level5.matches(Some("abc")).is_exact);

        // "xyz" does NOT contain "a" or "b", so level1 fails, level2 fails
        // but level3 also checks EqualTo("SPECIAL") which fails
        // so level4 fails, and NOT level4 succeeds
        assert!(!level4.matches(Some("xyz")).is_exact);
        assert!(level5.matches(Some("xyz")).is_exact);

        // "SPECIAL" matches level3 via EqualTo, and doesn't contain "FORBIDDEN"
        assert!(level4.matches(Some("SPECIAL")).is_exact);
        assert!(!level5.matches(Some("SPECIAL")).is_exact);
    }
}
