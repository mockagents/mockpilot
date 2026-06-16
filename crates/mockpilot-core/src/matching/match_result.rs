use serde::{Deserialize, Serialize};

/// Represents how well a request matched a pattern.
/// Distance of 0.0 = exact match, 1.0 = no match at all.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchResult {
    pub distance: f64,
    pub is_exact: bool,
    pub sub_results: Vec<WeightedMatchResult>,
    pub explanation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeightedMatchResult {
    pub result: MatchResult,
    pub weight: f64,
    pub field_name: String,
}

impl MatchResult {
    pub fn exact() -> Self {
        Self {
            distance: 0.0,
            is_exact: true,
            sub_results: vec![],
            explanation: None,
        }
    }

    pub fn exact_with_explanation(explanation: impl Into<String>) -> Self {
        Self {
            distance: 0.0,
            is_exact: true,
            sub_results: vec![],
            explanation: Some(explanation.into()),
        }
    }

    pub fn no_match(explanation: impl Into<String>) -> Self {
        Self {
            distance: 1.0,
            is_exact: false,
            sub_results: vec![],
            explanation: Some(explanation.into()),
        }
    }

    pub fn partial(distance: f64, explanation: impl Into<String>) -> Self {
        Self {
            distance: distance.clamp(0.0, 1.0),
            is_exact: false,
            sub_results: vec![],
            explanation: Some(explanation.into()),
        }
    }

    /// Aggregate weighted sub-results with early termination.
    /// If any required field (weight > 0) is a complete mismatch (distance == 1.0),
    /// bail out early instead of evaluating remaining patterns.
    pub fn aggregate_weighted(results: Vec<WeightedMatchResult>) -> Self {
        if results.is_empty() {
            return Self::exact();
        }

        let mut total_weight = 0.0;
        let mut weighted_distance = 0.0;
        let mut all_exact = true;

        // Check for early termination first
        for wr in &results {
            if wr.result.distance >= 1.0 && wr.weight >= 1.0 {
                let explanation = format!("Mismatch on field: {}", wr.field_name);
                return Self {
                    distance: 1.0,
                    is_exact: false,
                    sub_results: results,
                    explanation: Some(explanation),
                };
            }
        }

        for wr in &results {
            total_weight += wr.weight;
            weighted_distance += wr.result.distance * wr.weight;

            if !wr.result.is_exact {
                all_exact = false;
            }
        }

        let final_distance = if total_weight > 0.0 {
            weighted_distance / total_weight
        } else {
            0.0
        };

        Self {
            distance: final_distance,
            is_exact: all_exact,
            sub_results: results,
            explanation: None,
        }
    }
}

impl PartialEq for MatchResult {
    fn eq(&self, other: &Self) -> bool {
        (self.distance - other.distance).abs() < f64::EPSILON && self.is_exact == other.is_exact
    }
}

impl PartialOrd for MatchResult {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.distance.partial_cmp(&other.distance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_match_has_zero_distance() {
        let result = MatchResult::exact();
        assert!(result.is_exact);
        assert!((result.distance - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn no_match_has_max_distance() {
        let result = MatchResult::no_match("test");
        assert!(!result.is_exact);
        assert!((result.distance - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn early_termination_on_high_weight_mismatch() {
        let results = vec![
            WeightedMatchResult {
                result: MatchResult::exact(),
                weight: 10.0,
                field_name: "method".to_string(),
            },
            WeightedMatchResult {
                result: MatchResult::no_match("URL mismatch"),
                weight: 10.0,
                field_name: "url".to_string(),
            },
        ];

        let aggregated = MatchResult::aggregate_weighted(results);
        assert!(!aggregated.is_exact);
        assert!((aggregated.distance - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn aggregation_computes_weighted_average() {
        let results = vec![
            WeightedMatchResult {
                result: MatchResult::exact(),
                weight: 10.0,
                field_name: "method".to_string(),
            },
            WeightedMatchResult {
                result: MatchResult::partial(0.5, "partial match"),
                weight: 0.5,
                field_name: "header".to_string(),
            },
        ];

        let aggregated = MatchResult::aggregate_weighted(results);
        assert!(!aggregated.is_exact);
        // (0.0 * 10.0 + 0.5 * 0.5) / 10.5 ≈ 0.0238
        assert!(aggregated.distance < 0.03);
    }
}
