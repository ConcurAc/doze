use doze_common::identifier::StrongIdentifier;

use super::{Extension, PluginAccess, audio_ports::PortDirection};
use crate::plugin::Plugin;

/// Note-port discovery extension.
///
/// Declares the note (MIDI/MPE/CLAP) input and output ports a plugin exposes,
/// so the host knows it accepts note events. A plugin with no note inputs
/// (e.g. an audio effect) simply omits this extension. The core stays
/// format-neutral: each backend maps dialects and flags to its own API.
#[derive(Clone)]
pub struct NotePorts<P: Plugin> {
    /// Number of note ports in a direction.
    pub count: fn(&P, PortDirection) -> usize,

    /// Descriptor at `index` in `direction`.
    pub get: for<'p> fn(&'p P, PortDirection, usize) -> Option<&'p NotePortDescriptor>,
}

/// Metadata describing a single note port.
#[derive(Debug, Clone)]
pub struct NotePortDescriptor {
    /// Stable symbolic identifier, e.g. "midi_in".
    pub symbol: StrongIdentifier,

    /// Human-readable display name for the host UI.
    pub name: String,

    /// Note dialects this port accepts.
    pub supported_dialects: NoteDialects,

    /// Dialect the plugin would prefer the host to use.
    pub preferred_dialect: NoteDialects,
}

bitflags::bitflags! {
    /// Note dialects a port can speak, mirrored onto each backend's flags.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct NoteDialects: u32 {
        /// CLAP note events.
        const CLAP = 1 << 0;
        /// MIDI 1.0.
        const MIDI = 1 << 1;
        /// MIDI with MPE.
        const MIDI_MPE = 1 << 2;
        /// MIDI 2.0.
        const MIDI2 = 1 << 3;
    }
}

impl<P: Plugin> Extension for NotePorts<P> {}
impl<P: Plugin> PluginAccess<P> for NotePorts<P> {}
