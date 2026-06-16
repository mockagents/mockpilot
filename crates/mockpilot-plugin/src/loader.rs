use std::path::Path;

use crate::manifest::PluginManifest;

/// Loads and validates plugin manifests from plugin directories.
pub struct PluginLoader;

impl PluginLoader {
    /// Read and parse a `plugin.toml` manifest from the given plugin directory.
    pub fn load_manifest(plugin_dir: &Path) -> Result<PluginManifest, String> {
        let manifest_path = plugin_dir.join("plugin.toml");
        let content = std::fs::read_to_string(&manifest_path)
            .map_err(|e| format!("Failed to read plugin.toml: {}", e))?;
        toml::from_str(&content).map_err(|e| format!("Failed to parse plugin.toml: {}", e))
    }

    /// Validate that a manifest has all required fields populated correctly.
    pub fn validate_manifest(manifest: &PluginManifest) -> Result<(), String> {
        if manifest.name.is_empty() {
            return Err("Plugin name cannot be empty".to_string());
        }
        if manifest.version.is_empty() {
            return Err("Plugin version cannot be empty".to_string());
        }
        if manifest.entry_point.is_empty() {
            return Err("Plugin entry_point cannot be empty".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{PluginManifest, PluginPermissions, PluginType};
    use std::io::Write;

    #[test]
    fn test_load_manifest_from_dir() {
        let dir = std::env::temp_dir().join("mockpilot_test_plugin_loader");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let manifest_content = r#"
name = "test-plugin"
version = "1.0.0"
entry_point = "plugin.dll"
plugin_type = "request_matcher"
"#;
        let mut file = std::fs::File::create(dir.join("plugin.toml")).unwrap();
        file.write_all(manifest_content.as_bytes()).unwrap();

        let manifest = PluginLoader::load_manifest(&dir).unwrap();
        assert_eq!(manifest.name, "test-plugin");
        assert_eq!(manifest.version, "1.0.0");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_load_manifest_missing_file() {
        let dir = std::env::temp_dir().join("mockpilot_test_plugin_loader_missing");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let result = PluginLoader::load_manifest(&dir);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Failed to read"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_load_manifest_invalid_toml() {
        let dir = std::env::temp_dir().join("mockpilot_test_plugin_loader_invalid");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(dir.join("plugin.toml"), "not valid {{ toml").unwrap();

        let result = PluginLoader::load_manifest(&dir);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Failed to parse"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_validate_manifest_valid() {
        let manifest = PluginManifest {
            name: "valid".to_string(),
            version: "1.0.0".to_string(),
            description: None,
            entry_point: "plugin.dll".to_string(),
            plugin_type: PluginType::Lifecycle,
            permissions: PluginPermissions::default(),
        };
        assert!(PluginLoader::validate_manifest(&manifest).is_ok());
    }

    #[test]
    fn test_validate_manifest_empty_name() {
        let manifest = PluginManifest {
            name: "".to_string(),
            version: "1.0.0".to_string(),
            description: None,
            entry_point: "plugin.dll".to_string(),
            plugin_type: PluginType::Lifecycle,
            permissions: PluginPermissions::default(),
        };
        let result = PluginLoader::validate_manifest(&manifest);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("name"));
    }

    #[test]
    fn test_validate_manifest_empty_entry_point() {
        let manifest = PluginManifest {
            name: "test".to_string(),
            version: "1.0.0".to_string(),
            description: None,
            entry_point: "".to_string(),
            plugin_type: PluginType::Lifecycle,
            permissions: PluginPermissions::default(),
        };
        let result = PluginLoader::validate_manifest(&manifest);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("entry_point"));
    }

    #[test]
    fn test_validate_manifest_empty_version() {
        let manifest = PluginManifest {
            name: "test".to_string(),
            version: "".to_string(),
            description: None,
            entry_point: "plugin.dll".to_string(),
            plugin_type: PluginType::Lifecycle,
            permissions: PluginPermissions::default(),
        };
        let result = PluginLoader::validate_manifest(&manifest);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("version"));
    }
}
