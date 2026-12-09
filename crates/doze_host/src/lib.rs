//! Format-agnostic host: load a plugin library once, create instances, and
//! drive an instance as a [`doze_graph::Node`] with zero-copy planar buffers.
//!
//! Implement [`HostApi`] in the format backend (`doze_clap::Clap`,
//! `doze_vst3::Vst3`); this crate stays free of format-specific code.

mod api;
pub mod discovery;
mod descriptor;
mod error;
mod params;
mod state;
mod window;

/// The plugin-format seam implemented by each backend crate.
pub use api::HostApi;
/// Metadata for a plugin found during discovery.
pub use descriptor::PluginDescriptor;
/// Error returned when a plugin library fails to load or wrap.
pub use error::HostError;
/// Format-agnostic parameter access.
pub use params::{HostParams, ParamFlags, ParamId, ParamInfo};
/// Format-agnostic plugin state save/load.
pub use state::HostState;
/// Host-side window handle and the GUI the host drives.
pub use window::{GuiHost, GuiResizeHints, HostGui, WindowApi, WindowHandle};

/// Everything a format-agnostic host needs.
pub mod prelude {
    /// Host-side GUI request sink, window primitives, and error type from this crate.
    pub use crate::{GuiHost, HostApi, HostError, HostGui, WindowApi, WindowHandle};
    /// Plugin metadata and directory scanning.
    pub use crate::{PluginDescriptor, discovery};
    /// Parameter access from this crate.
    pub use crate::{HostParams, ParamFlags, ParamId, ParamInfo};
    /// State save/load from this crate.
    pub use crate::HostState;
    /// Resizing hints reported by plugin windows.
    pub use crate::window::GuiResizeHints;
    /// Graph node trait and audio buffer types used to drive an instance.
    pub use doze_graph::{Block, BlockMut, Node};
    /// Filesystem path type used by [`HostApi::load`](crate::HostApi::load).
    pub use std::path::Path;
}
