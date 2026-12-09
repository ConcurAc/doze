//! Format-agnostic host: load a plugin library once, create instances, and
//! drive an instance as a [`doze_graph::Node`] with zero-copy planar buffers.
//!
//! Implement [`HostApi`] in the format backend (`doze_clap::Clap`,
//! `doze_vst3::Vst3`); this crate stays free of format-specific code.

mod api;
pub mod discovery;
mod callbacks;
mod descriptor;
mod error;
/// Host-provided extensions (services the host exposes to a plugin).
pub mod extensions;
mod options;
mod params;
mod queue;
mod state;
mod timer;
mod window;

/// The plugin-format seam implemented by each backend crate.
pub use api::{HostApi, HostApiF32, HostApiF64};
/// Sink for plugin → host requests (restart/process/callback) and logs.
pub use callbacks::HostCallbacks;
/// Host-provided `log` extension level.
pub use extensions::LogLevel;
/// Metadata for a plugin found during discovery.
pub use descriptor::PluginDescriptor;
/// Error returned when a plugin library fails to load or wrap.
pub use error::HostError;
/// Tunable per-library instance limits (parameter queue capacity, batch size).
pub use options::HostOptions;
/// Format-agnostic parameter access.
pub use params::{HostParams, ParamFlags, ParamId, ParamInfo};
/// Lock-free parameter-event queue shared by the backends.
pub use queue::{ParamEvent, ParamEventQueue};
/// Format-agnostic plugin state save/load.
pub use state::HostState;
/// Host-side window handle and the GUI the host drives.
pub use window::{GuiHost, GuiResizeHints, HostGui, WindowApi, WindowHandle};

/// Main-thread pump for plugin timer callbacks.
pub use timer::{TimerPump, pump_timers};

/// Everything a format-agnostic host needs.
///
/// Names that differ from the plugin and graph preludes stay at the crate root:
/// `PluginDescriptor`, `ParamFlags`, `Block`, `BlockMut`, `Node`, and `Path`.
pub mod prelude {
    /// Host-side GUI request sink, window handle, and error type from this crate.
    pub use crate::{
        GuiHost, GuiResizeHints, HostApi, HostApiF32, HostApiF64, HostCallbacks, HostError, HostGui,
        HostOptions, LogLevel, WindowApi, WindowHandle,
    };
    /// Plugin metadata and directory scanning.
    pub use crate::discovery;
    /// Parameter access from this crate.
    pub use crate::{HostParams, ParamId, ParamInfo};
    /// Lock-free parameter-event queue shared by the backends.
    pub use crate::{ParamEvent, ParamEventQueue};
    /// State save/load from this crate.
    pub use crate::HostState;
}
