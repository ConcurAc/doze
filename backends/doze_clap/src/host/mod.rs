//! CLAP host: load a `.clap`, instantiate plugins, and drive them as
//! [`doze_graph`] nodes. Available with `features = ["host"]`.
//!
//! [`Clap`] implements [`doze_host::HostApi`], so format-agnostic host code
//! only names the trait.

mod gui;
mod instance;
mod library;
mod node;

pub use gui::ClapGui;
pub use instance::ClapInstance;
pub use library::ClapLibrary;
pub use node::ClapNode;

use std::{path::Path, sync::Arc};

use doze_host::HostError;

use crate::Clap;

impl doze_host::HostApi for Clap {
    type Library = Arc<ClapLibrary>;
    type Instance = ClapInstance;
    type Gui = ClapGui;
    type Node = ClapNode;

    fn load(path: &Path) -> Result<Self::Library, HostError> {
        ClapLibrary::load(path)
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
        ClapNode::new(instance)
    }
}
