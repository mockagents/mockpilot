use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Enhanced scenario with namespace isolation and timeouts.
/// Fixes WireMock's limitations: no isolation, no timeouts, no visualization.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    pub current_state: String,
    #[serde(default)]
    pub states: Vec<ScenarioState>,
    #[serde(default)]
    pub transitions: Vec<StateTransition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<ScenarioTimeout>,
    pub created_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_transition_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioState {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// UI positioning for state machine visualizer
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateTransition {
    pub from_state: String,
    pub to_state: String,
    pub trigger_stub_id: uuid::Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioTimeout {
    pub duration_seconds: u64,
    pub target_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

impl Scenario {
    pub const STARTED: &'static str = "Started";

    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            namespace: None,
            current_state: Self::STARTED.to_string(),
            states: vec![ScenarioState {
                name: Self::STARTED.to_string(),
                description: None,
                position: None,
            }],
            transitions: vec![],
            timeout: None,
            created_at: Utc::now(),
            last_transition_at: None,
        }
    }

    pub fn transition_to(&mut self, new_state: &str) {
        self.current_state = new_state.to_string();
        self.last_transition_at = Some(Utc::now());
    }

    pub fn reset(&mut self) {
        self.current_state = Self::STARTED.to_string();
        self.last_transition_at = Some(Utc::now());
    }

    pub fn is_timed_out(&self) -> bool {
        if let (Some(timeout), Some(last_transition)) = (&self.timeout, &self.last_transition_at) {
            let elapsed = Utc::now()
                .signed_duration_since(*last_transition)
                .num_seconds();
            elapsed > timeout.duration_seconds as i64
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn test_scenario_new_starts_in_started_state() {
        let s = Scenario::new("test-scenario");
        assert_eq!(s.name, "test-scenario");
        assert_eq!(s.current_state, Scenario::STARTED);
        assert!(s.last_transition_at.is_none());
        assert_eq!(s.states.len(), 1);
        assert_eq!(s.states[0].name, "Started");
    }

    #[test]
    fn test_scenario_transition_to() {
        let mut s = Scenario::new("test");
        s.transition_to("step_2");
        assert_eq!(s.current_state, "step_2");
        assert!(s.last_transition_at.is_some());
    }

    #[test]
    fn test_scenario_reset() {
        let mut s = Scenario::new("test");
        s.transition_to("step_2");
        assert_eq!(s.current_state, "step_2");
        s.reset();
        assert_eq!(s.current_state, Scenario::STARTED);
    }

    #[test]
    fn test_scenario_not_timed_out_without_timeout_config() {
        let mut s = Scenario::new("test");
        s.transition_to("step_2");
        assert!(!s.is_timed_out());
    }

    #[test]
    fn test_scenario_not_timed_out_without_transition() {
        let mut s = Scenario::new("test");
        s.timeout = Some(ScenarioTimeout {
            duration_seconds: 1,
            target_state: "Started".to_string(),
        });
        // No transition yet, so last_transition_at is None
        assert!(!s.is_timed_out());
    }

    #[test]
    fn test_scenario_timed_out() {
        let mut s = Scenario::new("test");
        s.timeout = Some(ScenarioTimeout {
            duration_seconds: 1,
            target_state: "Started".to_string(),
        });
        // Simulate a transition that happened 5 seconds ago
        s.last_transition_at = Some(Utc::now() - Duration::seconds(5));
        assert!(s.is_timed_out());
    }

    #[test]
    fn test_scenario_not_timed_out_within_duration() {
        let mut s = Scenario::new("test");
        s.timeout = Some(ScenarioTimeout {
            duration_seconds: 3600,
            target_state: "Started".to_string(),
        });
        s.transition_to("step_2");
        assert!(!s.is_timed_out());
    }

    #[test]
    fn test_scenario_state_matching_logic() {
        // Simulates the matching logic from handler.rs:
        // A stub requires state "step_2", but scenario is in "Started" -> no match
        let s = Scenario::new("my-scenario");
        let required_state = "step_2";
        assert_ne!(s.current_state, required_state);

        // After transition to "step_2" -> should match
        let mut s2 = s.clone();
        s2.transition_to("step_2");
        assert_eq!(s2.current_state, required_state);
    }

    #[test]
    fn test_scenario_auto_create_has_started_state() {
        // Simulates auto-creation in handler: new scenario should be in "Started"
        let s = Scenario::new("auto-created");
        assert_eq!(s.current_state, Scenario::STARTED);
        assert_eq!(s.current_state, "Started");
    }
}
