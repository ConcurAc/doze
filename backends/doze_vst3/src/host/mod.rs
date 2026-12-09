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

use doze_common::sample::SampleFormatOf;
use doze_host::HostError;

use crate::Vst3;

impl doze_host::HostApi for Vst3 {
    const SUFFIX: &'static str = "vst3";

    type Library = Arc<Vst3Library>;
    type Instance = Vst3Instance;
    type Gui = Vst3Gui;
    type Params = Vst3Params;
    type State = Vst3State;
    type Node<S: doze_common::sample::SampleFormatOf> = Vst3Node<S>;

    fn load(path: &Path) -> Result<Self::Library, HostError> {
        Vst3Library::load(path)
    }

    fn instantiate_class<S: SampleFormatOf>(
        library: &Self::Library,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        class: usize,
    ) -> Result<Self::Instance, HostError> {
        library.instantiate_class_with(S::FORMAT, sample_rate, channels, frames, class)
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

    fn node<S: SampleFormatOf>(instance: Self::Instance) -> Self::Node<S> {
        Vst3Node::new(instance)
    }

    fn set_gui_host(library: &Self::Library, host: Arc<dyn doze_host::GuiHost>) {
        library.set_gui_host(host);
    }

    fn set_host_callbacks(library: &Self::Library, callbacks: Arc<dyn doze_host::HostCallbacks>) {
        library.set_callbacks(callbacks);
    }
}

impl doze_host::HostApiF32 for Vst3 {}
impl doze_host::HostApiF64 for Vst3 {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vst3_exposes_f32_and_f64_nodes() {
        fn node_accepts<S: SampleFormatOf, N: doze_graph::Node<S>>() {}
        node_accepts::<f32, <Vst3 as doze_host::HostApi>::Node<f32>>();
        node_accepts::<f64, <Vst3 as doze_host::HostApi>::Node<f64>>();
    }

    #[test]
    fn vst3_is_f32_and_f64_capable() {
        fn f32_capable<A: doze_host::HostApiF32>() {}
        fn f64_capable<A: doze_host::HostApiF64>() {}
        f32_capable::<Vst3>();
        f64_capable::<Vst3>();
    }
}
