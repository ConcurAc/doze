//! Format-agnostic host seam.
//!
//! [`HostApi`] is the one trait a backend crate (`doze_clap`, `doze_vst3`)
//! implements to let `doze_host` load and drive that format. Mirror of
//! `doze_plugin::PluginApi`: the format crate owns every FFI detail, and the
//! host side stays free of `clap-sys`/VST3 types.
//!
//! Generic host code is written once against `A: HostApi`; the backend's
//! concrete types arrive through the associated types.

use std::{path::Path, sync::Arc};

use crate::{
    callbacks::HostCallbacks, descriptor::PluginDescriptor, error::HostError, params::HostParams,
    state::HostState, window::{GuiHost, HostGui},
};

/// A plugin format a host can load and run.
///
/// Implemented in the backend crate for the format marker type
/// (`doze_clap::Clap`, later `doze_vst3::Vst3`).
pub trait HostApi: Sized {
    /// Library file-extension (without the dot) that [`discovery::scan`] looks
    /// for: `"clap"` files, `"vst3"` bundles.
    ///
    /// [`discovery::scan`]: crate::discovery::scan
    const SUFFIX: &'static str;

    /// A loaded plugin library, shared by the instances it creates.
    type Library: Send + Sync;
    /// An activated, ready-to-render plugin instance.
    type Instance: Send;
    /// The plugin's window, when it exposes one.
    type Gui: HostGui;
    /// The plugin's parameters, when it exposes any.
    type Params: HostParams;
    /// The plugin's serializable state.
    type State: HostState;
    /// Sample type this backend's node processes (`f32` or `f64`).
    type Sample: doze_common::sample::Sample;
    /// A [`doze_graph::Node`] that drives this instance at [`Self::Sample`].
    type Node: doze_graph::Node<Self::Sample>;

    /// Open a library and run the format's one-time entry `init`.
    fn load(path: &Path) -> Result<Self::Library, HostError>;

    /// Create, validate and activate the first class in `library`.
    fn instantiate(
        library: &Self::Library,
        sample_rate: f64,
        channels: usize,
        frames: usize,
    ) -> Result<Self::Instance, HostError> {
        Self::instantiate_class(library, sample_rate, channels, frames, 0)
    }

    /// Create, validate and activate the class at `class`, matching the order
    /// of [`descriptors`](Self::descriptors).
    fn instantiate_class(
        library: &Self::Library,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        class: usize,
    ) -> Result<Self::Instance, HostError>;

    /// Metadata for every plugin class in `library`, without instantiating.
    fn descriptors(library: &Self::Library) -> Vec<PluginDescriptor>;

    /// The instance's window handle, if the plugin exposes a GUI.
    fn gui(instance: &Self::Instance) -> Option<Self::Gui>;

    /// The instance's parameters, if the plugin exposes any.
    fn params(instance: &Self::Instance) -> Option<Self::Params>;

    /// The instance's state handle, if the plugin can save or load state.
    fn state(instance: &Self::Instance) -> Option<Self::State>;

    /// Wrap an activated instance as a graph node.
    fn node(instance: Self::Instance) -> Self::Node;

    /// Install the sink that receives GUI requests (resize/show/hide/close).
    /// Call once, before creating instances from `library`.
    fn set_gui_host(library: &Self::Library, host: Arc<dyn GuiHost>);

    /// Install the sink that receives restart/process/callback requests.
    /// Call once, before creating instances from `library`.
    fn set_host_callbacks(library: &Self::Library, callbacks: Arc<dyn HostCallbacks>);
}
