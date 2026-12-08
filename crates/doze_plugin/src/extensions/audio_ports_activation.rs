use crate::{
    extensions::{
        Extension, PluginAccess,
        audio_ports::PortDirection,
    },
    plugin::Plugin,
};

/// Dynamic activation of audio ports (`clap.audio-ports-activation`).
///
/// Lets the host enable or disable individual ports without deactivating the
/// plugin. CLAP-only; the VST3 backend registers it without exposing callbacks.
pub struct AudioPortsActivation<P: Plugin> {
    /// True if ports can change while processing.
    pub can_activate_while_processing: fn(&P) -> bool,
    /// Activate or deactivate one port. `sample_size` is the frame count.
    pub set_active: fn(&mut P, PortDirection, usize, bool, u32) -> bool,
}

impl<P: Plugin> Extension for AudioPortsActivation<P> {}
impl<P: Plugin> PluginAccess<P> for AudioPortsActivation<P> {}
