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

pub use gui::Vst3Gui;
pub use instance::Vst3Instance;
pub use library::Vst3Library;
pub use node::Vst3Node;

use std::{path::Path, sync::Arc};

use doze_host::HostError;

use crate::Vst3;

impl doze_host::HostApi for Vst3 {
    type Library = Arc<Vst3Library>;
    type Instance = Vst3Instance;
    type Gui = Vst3Gui;
    type Node = Vst3Node;

    fn load(path: &Path) -> Result<Self::Library, HostError> {
        Vst3Library::load(path)
    }

    fn instantiate(
        library: &Self::Library,
        sample_rate: f64,
        channels: usize,
        frames: usize,
    ) -> Result<Self::Instance, HostError> {
        library.instantiate(sample_rate, channels, frames)
    }

    fn gui(instance: &Self::Instance) -> Option<Self::Gui> {
        instance.gui()
    }

    fn node(instance: Self::Instance) -> Self::Node {
        Vst3Node::new(instance)
    }
}
