use std::collections::HashMap;
use std::path::PathBuf;

use crate::loader::PluginLoader;
use crate::manifest::{PluginManifest, PluginType};
use crate::traits::Plugin;

/// A loaded plugin instance paired with its manifest.
pub struct LoadedPlugin {
    pub manifest: PluginManifest,
    pub instance: Box<dyn Plugin>,
}

/// Registry that discovers, tracks, and manages plugin instances.
pub struct PluginRegistry {
    plugins_dir: PathBuf,
    loaded_plugins: HashMap<String, LoadedPlugin>,
}

impl PluginRegistry {
    pub fn new(plugins_dir: impl Into<PathBuf>) -> Self {
        Self {
            plugins_dir: plugins_dir.into(),
            loaded_plugins: HashMap::new(),
        }
    }

    /// Scan the plugins directory for subdirectories containing `plugin.toml`.
    /// Returns a list of all valid manifests found.
    pub fn scan_plugins(&self) -> Vec<PluginManifest> {
        let mut manifests = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&self.plugins_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    match PluginLoader::load_manifest(&path) {
                        Ok(manifest) => {
                            if PluginLoader::validate_manifest(&manifest).is_ok() {
                                manifests.push(manifest);
                            }
                        }
                        Err(_) => continue,
                    }
                }
            }
        }
        manifests
    }

    /// Return the plugins directory path.
    pub fn plugins_dir(&self) -> &PathBuf {
        &self.plugins_dir
    }

    /// Register a plugin instance with its manifest.
    pub fn register(&mut self, manifest: PluginManifest, instance: Box<dyn Plugin>) {
        let name = manifest.name.clone();
        self.loaded_plugins
            .insert(name, LoadedPlugin { manifest, instance });
    }

    /// List manifests of all currently loaded plugins.
    pub fn list_loaded(&self) -> Vec<&PluginManifest> {
        self.loaded_plugins.values().map(|p| &p.manifest).collect()
    }

    /// Get references to all loaded plugins of type RequestMatcher.
    pub fn get_matchers(&self) -> Vec<&dyn Plugin> {
        self.loaded_plugins
            .values()
            .filter(|p| matches!(p.manifest.plugin_type, PluginType::RequestMatcher))
            .map(|p| p.instance.as_ref())
            .collect()
    }

    /// Get references to all loaded plugins of type ResponseTransformer.
    pub fn get_transformers(&self) -> Vec<&dyn Plugin> {
        self.loaded_plugins
            .values()
            .filter(|p| matches!(p.manifest.plugin_type, PluginType::ResponseTransformer))
            .map(|p| p.instance.as_ref())
            .collect()
    }

    /// Get references to all loaded plugins of type Lifecycle.
    pub fn get_lifecycle_plugins(&self) -> Vec<&dyn Plugin> {
        self.loaded_plugins
            .values()
            .filter(|p| matches!(p.manifest.plugin_type, PluginType::Lifecycle))
            .map(|p| p.instance.as_ref())
            .collect()
    }

    /// Unload a specific plugin by name. Returns true if it was found and removed.
    pub fn unload(&mut self, name: &str) -> bool {
        self.loaded_plugins.remove(name).is_some()
    }

    /// Unload all plugins.
    pub fn unload_all(&mut self) {
        self.loaded_plugins.clear();
    }

    /// Number of loaded plugins.
    pub fn loaded_count(&self) -> usize {
        self.loaded_plugins.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{PluginPermissions, PluginType};
    use async_trait::async_trait;

    struct DummyPlugin {
        name: String,
    }

    #[async_trait]
    impl Plugin for DummyPlugin {
        fn name(&self) -> &str {
            &self.name
        }
        fn version(&self) -> &str {
            "0.1.0"
        }
    }

    fn test_manifest(name: &str, plugin_type: PluginType) -> PluginManifest {
        PluginManifest {
            name: name.to_string(),
            version: "1.0.0".to_string(),
            description: None,
            entry_point: "plugin.dll".to_string(),
            plugin_type,
            permissions: PluginPermissions::default(),
        }
    }

    #[test]
    fn test_register_and_list() {
        let mut registry = PluginRegistry::new("/tmp/plugins");
        assert_eq!(registry.loaded_count(), 0);

        registry.register(
            test_manifest("matcher1", PluginType::RequestMatcher),
            Box::new(DummyPlugin {
                name: "matcher1".to_string(),
            }),
        );

        assert_eq!(registry.loaded_count(), 1);
        let loaded = registry.list_loaded();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "matcher1");
    }

    #[test]
    fn test_get_matchers_and_transformers() {
        let mut registry = PluginRegistry::new("/tmp/plugins");

        registry.register(
            test_manifest("m1", PluginType::RequestMatcher),
            Box::new(DummyPlugin {
                name: "m1".to_string(),
            }),
        );
        registry.register(
            test_manifest("t1", PluginType::ResponseTransformer),
            Box::new(DummyPlugin {
                name: "t1".to_string(),
            }),
        );
        registry.register(
            test_manifest("l1", PluginType::Lifecycle),
            Box::new(DummyPlugin {
                name: "l1".to_string(),
            }),
        );

        assert_eq!(registry.get_matchers().len(), 1);
        assert_eq!(registry.get_matchers()[0].name(), "m1");

        assert_eq!(registry.get_transformers().len(), 1);
        assert_eq!(registry.get_transformers()[0].name(), "t1");

        assert_eq!(registry.get_lifecycle_plugins().len(), 1);
        assert_eq!(registry.get_lifecycle_plugins()[0].name(), "l1");
    }

    #[test]
    fn test_unload_single() {
        let mut registry = PluginRegistry::new("/tmp/plugins");
        registry.register(
            test_manifest("p1", PluginType::Lifecycle),
            Box::new(DummyPlugin {
                name: "p1".to_string(),
            }),
        );
        assert_eq!(registry.loaded_count(), 1);

        assert!(registry.unload("p1"));
        assert_eq!(registry.loaded_count(), 0);

        // Unloading again returns false
        assert!(!registry.unload("p1"));
    }

    #[test]
    fn test_unload_all() {
        let mut registry = PluginRegistry::new("/tmp/plugins");
        registry.register(
            test_manifest("a", PluginType::Lifecycle),
            Box::new(DummyPlugin {
                name: "a".to_string(),
            }),
        );
        registry.register(
            test_manifest("b", PluginType::RequestMatcher),
            Box::new(DummyPlugin {
                name: "b".to_string(),
            }),
        );
        assert_eq!(registry.loaded_count(), 2);

        registry.unload_all();
        assert_eq!(registry.loaded_count(), 0);
    }

    #[test]
    fn test_scan_plugins_with_valid_manifests() {
        let base = std::env::temp_dir().join("mockpilot_test_registry_scan");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        // Create two plugin directories with valid manifests
        let plugin1_dir = base.join("plugin-alpha");
        std::fs::create_dir_all(&plugin1_dir).unwrap();
        std::fs::write(
            plugin1_dir.join("plugin.toml"),
            r#"
name = "alpha"
version = "1.0.0"
entry_point = "alpha.dll"
plugin_type = "request_matcher"
"#,
        )
        .unwrap();

        let plugin2_dir = base.join("plugin-beta");
        std::fs::create_dir_all(&plugin2_dir).unwrap();
        std::fs::write(
            plugin2_dir.join("plugin.toml"),
            r#"
name = "beta"
version = "2.0.0"
entry_point = "beta.so"
plugin_type = "lifecycle"
"#,
        )
        .unwrap();

        // Also a directory without plugin.toml (should be skipped)
        let no_manifest_dir = base.join("no-manifest");
        std::fs::create_dir_all(&no_manifest_dir).unwrap();

        let registry = PluginRegistry::new(&base);
        let manifests = registry.scan_plugins();
        assert_eq!(manifests.len(), 2);

        let names: Vec<&str> = manifests.iter().map(|m| m.name.as_str()).collect();
        assert!(names.contains(&"alpha"));
        assert!(names.contains(&"beta"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_scan_plugins_nonexistent_dir() {
        let registry = PluginRegistry::new("/tmp/mockpilot_nonexistent_dir_12345");
        let manifests = registry.scan_plugins();
        assert!(manifests.is_empty());
    }
}
