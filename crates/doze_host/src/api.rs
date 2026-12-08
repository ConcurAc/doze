//! Format-agnostic host seam.
//!
//! [`HostApi`] is the one trait a backend crate (`doze_clap`, `doze_vst3`)
//! implements to let `doze_host` load and drive that format. Mirror of
//! `doze_plugin::PluginApi`: the format crate owns every FFI detail, and the
//! host side stays free of `clap-sys`/VST3 types.
//!
//! Generic host code is written once against `A: HostApi`; the backend's
//! concrete types arrive through the associated types.

use std::path::Path;

use crate::{error::HostError, window::HostGui};

/// A plugin format a host can load and run.
///
/// Implemented in the backend crate for the format marker type
/// (`doze_clap::Clap`, later `doze_vst3::Vst3`).
pub trait HostApi: Sized {
    /// A loaded plugin library, shared by the instances it creates.
    type Library: Send + Sync;
    /// An activated, ready-to-render plugin instance.
    type Instance: Send;
    /// The plugin's window, when it exposes one.
    type Gui: HostGui;
    /// A [`doze_graph::Node`] that drives this instance.
    type Node: doze_graph::Node<f32>;

    /// Open a library and run the format's one-time entry `init`.
    fn load(path: &Path) -> Result<Self::Library, HostError>;

    /// Create, validate and activate one instance from `library`.
    fn instantiate(
        library: &Self::Library,
        sample_rate: f64,
        channels: usize,
        frames: usize,
    ) -> Result<Self::Instance, HostError>;

    /// The instance's window handle, if the plugin exposes a GUI.
    fn gui(instance: &Self::Instance) -> Option<Self::Gui>;

    /// Wrap an activated instance as a graph node.
    fn node(instance: Self::Instance) -> Self::Node;
}
