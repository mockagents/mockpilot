pub mod loader;
pub mod manifest;
pub mod registry;
pub mod traits;

pub use loader::PluginLoader;
pub use manifest::{PluginManifest, PluginPermissions, PluginType};
pub use registry::PluginRegistry;
pub use traits::{Plugin, PluginError};
