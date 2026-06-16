use serde::{Deserialize, Serialize};

/// Describes a plugin's metadata, loaded from `plugin.toml` in each plugin directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    pub version: String,
    pub description: Option<String>,
    /// Relative path to the plugin binary (e.g., "plugin.dll", "plugin.so", "plugin.wasm")
    pub entry_point: String,
    pub plugin_type: PluginType,
    #[serde(default)]
    pub permissions: PluginPermissions,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PluginType {
    RequestMatcher,
    ResponseTransformer,
    Lifecycle,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginPermissions {
    #[serde(default)]
    pub filesystem: bool,
    #[serde(default)]
    pub network: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_manifest_from_toml() {
        let toml_str = r#"
name = "my-matcher"
version = "1.0.0"
description = "A custom request matcher plugin"
entry_point = "plugin.dll"
plugin_type = "request_matcher"

[permissions]
filesystem = false
network = true
"#;
        let manifest: PluginManifest = toml::from_str(toml_str).unwrap();
        assert_eq!(manifest.name, "my-matcher");
        assert_eq!(manifest.version, "1.0.0");
        assert_eq!(
            manifest.description.as_deref(),
            Some("A custom request matcher plugin")
        );
        assert_eq!(manifest.entry_point, "plugin.dll");
        assert_eq!(manifest.plugin_type, PluginType::RequestMatcher);
        assert!(!manifest.permissions.filesystem);
        assert!(manifest.permissions.network);
    }

    #[test]
    fn test_parse_manifest_minimal() {
        let toml_str = r#"
name = "simple"
version = "0.1.0"
entry_point = "plugin.so"
plugin_type = "lifecycle"
"#;
        let manifest: PluginManifest = toml::from_str(toml_str).unwrap();
        assert_eq!(manifest.name, "simple");
        assert!(manifest.description.is_none());
        assert_eq!(manifest.plugin_type, PluginType::Lifecycle);
        // Default permissions
        assert!(!manifest.permissions.filesystem);
        assert!(!manifest.permissions.network);
    }

    #[test]
    fn test_parse_response_transformer_type() {
        let toml_str = r#"
name = "transform"
version = "0.1.0"
entry_point = "transform.dll"
plugin_type = "response_transformer"
"#;
        let manifest: PluginManifest = toml::from_str(toml_str).unwrap();
        assert_eq!(manifest.plugin_type, PluginType::ResponseTransformer);
    }

    #[test]
    fn test_serialize_manifest_roundtrip() {
        let manifest = PluginManifest {
            name: "roundtrip".to_string(),
            version: "2.0.0".to_string(),
            description: Some("Test roundtrip".to_string()),
            entry_point: "plugin.wasm".to_string(),
            plugin_type: PluginType::RequestMatcher,
            permissions: PluginPermissions {
                filesystem: true,
                network: false,
            },
        };
        let serialized = toml::to_string(&manifest).unwrap();
        let deserialized: PluginManifest = toml::from_str(&serialized).unwrap();
        assert_eq!(deserialized.name, manifest.name);
        assert_eq!(deserialized.version, manifest.version);
        assert_eq!(deserialized.plugin_type, manifest.plugin_type);
        assert_eq!(deserialized.permissions.filesystem, true);
        assert_eq!(deserialized.permissions.network, false);
    }
}
