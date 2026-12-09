//! CLAP host: load a `.clap`, instantiate plugins, and drive them as
//! [`doze_graph`] nodes. Available with `features = ["host"]`.
//!
//! [`Clap`] implements [`doze_host::HostApi`], so format-agnostic host code
//! only names the trait.

mod gui;
mod instance;
mod library;
mod node;
mod params;
mod raw;
mod state;

pub use gui::ClapGui;
pub use instance::ClapInstance;
pub use library::ClapLibrary;
pub use node::ClapNode;
pub use params::ClapParams;
pub use state::ClapState;

use std::{path::Path, sync::Arc};

use doze_common::sample::SampleFormatOf;
use doze_host::HostError;

use crate::Clap;

impl doze_host::HostApi for Clap {
    const SUFFIX: &'static str = "clap";

    type Library = Arc<ClapLibrary>;
    type Instance = ClapInstance;
    type Gui = ClapGui;
    type Params = ClapParams;
    type State = ClapState;
    type Node<S: doze_common::sample::SampleFormatOf> = ClapNode;

    fn load(path: &Path) -> Result<Self::Library, HostError> {
        ClapLibrary::load(path)
    }

    fn instantiate_class<S: SampleFormatOf>(
        library: &Self::Library,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        class: usize,
    ) -> Result<Self::Instance, HostError> {
        if S::FORMAT != doze_common::sample::SampleFormat::F32 {
            return Err(HostError::Unsupported);
        }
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

    fn node<S: SampleFormatOf>(instance: Self::Instance) -> Self::Node<S> {
        assert_eq!(
            S::FORMAT,
            doze_common::sample::SampleFormat::F32,
            "CLAP is f32-only"
        );
        ClapNode::new(instance)
    }

    fn set_gui_host(library: &Self::Library, host: Arc<dyn doze_host::GuiHost>) {
        library.set_gui_host(host);
    }

    fn set_host_callbacks(library: &Self::Library, callbacks: Arc<dyn doze_host::HostCallbacks>) {
        library.set_callbacks(callbacks);
    }
}

impl doze_host::HostApiF32 for Clap {}
