pub use doze_common as common;
pub use doze_plugin as plugin;

#[cfg(feature = "clap")]
pub use doze_clap as clap;
#[cfg(feature = "vst3")]
pub use doze_vst3 as vst3;

pub mod prelude {
    pub use doze_common::prelude::*;
    pub use doze_plugin::prelude::*;

    #[cfg(feature = "clap")]
    pub use crate::clap::Clap;
    #[cfg(feature = "vst3")]
    pub use crate::vst3::Vst3;
}
