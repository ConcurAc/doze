//! Metadata for a plugin found during discovery.

/// One plugin class inside a library, independent of its format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginDescriptor {
    /// Stable identifier within the plugin's format.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Vendor or manufacturer.
    pub vendor: String,
    /// Version string; empty when the format does not report one.
    pub version: String,
    /// Free-form category (for example `"instrument"`), when known.
    pub category: Option<String>,
}
