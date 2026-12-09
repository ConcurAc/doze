pub use doze_common as common;
pub use doze_plugin as plugin;

#[cfg(feature = "clap")]
pub use doze_clap as clap;
#[cfg(feature = "vst3")]
pub use doze_vst3 as vst3;

#[cfg(feature = "host")]
pub use doze_host as host;

pub mod prelude {
    pub use doze_common::prelude::*;
    pub use doze_plugin::prelude::*;

    #[cfg(feature = "clap")]
    pub use crate::clap::Clap;
    #[cfg(feature = "vst3")]
    pub use crate::vst3::Vst3;

    // Host-side names that do not collide with the plugin prelude. Anything
    // else (notably the host's own `WindowApi`/`WindowHandle`) is reached
    // through `doze::host::prelude` so the two window models stay distinct.
    #[cfg(feature = "host")]
    pub use doze_host::{
        GuiHost, GuiResizeHints, HostApi, HostError, HostGui, HostParams, HostState, ParamFlags,
        ParamId, ParamInfo, PluginDescriptor,
    };
    #[cfg(feature = "host")]
    pub use doze_graph::{Block, BlockMut, Node};
}
