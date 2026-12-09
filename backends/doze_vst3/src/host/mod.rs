//! VST3 host: load a module, instantiate plugins, and drive them as
//! [`doze_graph`] nodes. Available with `features = ["host"]`.
//!
//! [`Vst3`] implements [`doze_host::HostApi`], so format-agnostic host code
//! only names the trait.

mod frame;
mod gui;
mod handler;
mod instance;
mod library;
mod node;
mod param_changes;
mod params;
mod raw;
mod state;

pub use gui::Vst3Gui;
pub use instance::Vst3Instance;
pub use library::Vst3Library;
pub use node::Vst3Node;
pub use params::Vst3Params;
pub use state::Vst3State;

use std::{path::Path, sync::Arc};

use doze_host::HostError;

use crate::Vst3;

impl doze_host::HostApi for Vst3 {
    const SUFFIX: &'static str = "vst3";

    type Library = Arc<Vst3Library>;
    type Instance = Vst3Instance;
    type Gui = Vst3Gui;
    type Params = Vst3Params;
    type State = Vst3State;
    type Sample = f32;
    type Node = Vst3Node;

    fn load(path: &Path) -> Result<Self::Library, HostError> {
        Vst3Library::load(path)
    }

    fn instantiate_class(
        library: &Self::Library,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        class: usize,
    ) -> Result<Self::Instance, HostError> {
        library.instantiate_class(sample_rate, channels, frames, class)
    }

    fn descriptors(library: &Self::Library) -> Vec<doze_host::PluginDescriptor> {
        library.descriptors()
    }

    fn gui(instance: &Self::Instance) -> Option<Self::Gui> {
        instance.gui()
    }

    fn params(instance: &Self::Instance) -> Option<Self::Params> {
        instance.params()
    }

    fn state(instance: &Self::Instance) -> Option<Self::State> {
        instance.state()
    }

    fn node(instance: Self::Instance) -> Self::Node {
        Vst3Node::new(instance)
    }

    fn set_gui_host(library: &Self::Library, host: Arc<dyn doze_host::GuiHost>) {
        library.set_gui_host(host);
    }

    fn set_host_callbacks(library: &Self::Library, callbacks: Arc<dyn doze_host::HostCallbacks>) {
        library.set_callbacks(callbacks);
    }
}
