//! Format-agnostic plugin state (presets and session persistence).
//!
//! [`HostState`] serializes an instance's opaque state to bytes and restores
//! it. The host stores the bytes; their layout is the plugin's business.

/// A plugin instance's serializable state.
///
/// Handles are cheap to keep after [`HostApi::node`](crate::HostApi::node)
/// consumes the instance, like parameter handles.
pub trait HostState {
    /// Serialize the plugin's state. `None` when the plugin cannot save.
    fn save(&self) -> Option<Vec<u8>>;

    /// Restore bytes previously produced by [`save`](Self::save).
    ///
    /// Returns whether the plugin accepted them.
    fn load(&self, data: &[u8]) -> bool;
}
