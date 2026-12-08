use std::sync::Arc;

use doze_plugin::{
    extensions::{
        Bridge, Extension, IntoPayload,
        audio_ports::{AudioPortDescriptor, PortDirection},
        note_ports::NotePortDescriptor,
        params::Param,
    },
    gui::{EditSink, WindowApi, WindowHandle},
    plugin::Plugin,
};

/// VST3 audio-ports extension mapping.
pub mod audio_ports;
/// VST3 audio-ports-activation placeholder.
pub mod audio_ports_activation;
/// VST3 GUI extension mapping.
pub mod gui;
/// VST3 latency extension mapping.
pub mod latency;
/// VST3 note-ports extension mapping.
pub mod note_ports;
/// VST3 params extension mapping.
pub mod params;
/// VST3 render extension placeholder.
pub mod render;
/// VST3 state extension mapping.
pub mod state;
/// VST3 state-context placeholder.
pub mod state_context;
/// VST3 tail extension placeholder.
pub mod tail;

/// Type-erased seam from a doze extension to the VST3 backend.
///
/// Each registered extension keeps both its original `Arc<dyn Extension>`
/// (so the adapter can downcast to the concrete `Params<P>` / `AudioPorts<P>` /
/// `Latency<P>`) and a payload of plain function pointers monomorphized over the
/// plugin type. This is the VST3 analogue of CLAP's extension vtables: the core
/// stays format-neutral, and the concrete plugin type is erased before the COM
/// objects ever see it.
#[derive(Clone)]
pub struct Vst3Bridge {
    /// Erased, backend-specific function pointers.
    pub payload: Vst3Payload,
    /// The original extension, kept for downcasting in the payload adapters.
    pub extension: Arc<dyn Extension>,
}

impl Bridge for Vst3Bridge {
    type Payload = Vst3Payload;

    fn wrap<E>(extension: E) -> Self
    where
        E: Extension + IntoPayload<Self>, {
        Self {
            payload: E::payload(),
            extension: Arc::new(extension),
        }
    }

    fn extension(&self) -> &dyn Extension {
        self.extension.as_ref()
    }
}

/// The backend-specific payload of one extension.
#[derive(Clone)]
pub enum Vst3Payload {
    /// Parameter accessors.
    Params(Vst3Params),
    /// Audio-port accessors.
    AudioPorts(Vst3AudioPorts),
    /// Static-latency accessor.
    Latency(Vst3Latency),
    /// Note-port accessors (not exposed by VST3).
    NotePorts(Vst3NotePorts),
    /// State save/load accessors.
    State(Vst3State),
    /// GUI accessors.
    Gui(Vst3Gui),
    /// Extension has no VST3 representation; registered but not exposed.
    None,
}

/// Erased GUI accessors, used by the controller's `IPlugView`.
#[derive(Clone)]
pub struct Vst3Gui {
    /// Create the plugin window for a given native API.
    pub create: fn(&dyn Extension, &mut dyn Plugin, WindowApi, bool) -> bool,
    /// Destroy the plugin window.
    pub destroy: fn(&dyn Extension, &mut dyn Plugin),
    /// Embed the window in a host-provided parent, or float it.
    pub set_parent: fn(&dyn Extension, &mut dyn Plugin, Option<WindowHandle>),
    /// Show the window.
    pub show: fn(&dyn Extension, &mut dyn Plugin) -> bool,
    /// Hide the window.
    pub hide: fn(&dyn Extension, &mut dyn Plugin) -> bool,
    /// Current window size in logical pixels.
    pub get_size: fn(&dyn Extension, &dyn Plugin) -> Option<(u32, u32)>,
    /// Resize the window.
    pub set_size: fn(&dyn Extension, &mut dyn Plugin, u32, u32) -> bool,
    /// Whether the window can be resized.
    pub can_resize: fn(&dyn Extension, &dyn Plugin) -> bool,
    /// Install the editor's edit sink.
    pub set_edit_sink: fn(&dyn Extension, &mut dyn Plugin, EditSink),
}

/// Erased parameter accessors.
#[derive(Clone)]
pub struct Vst3Params {
    /// Number of parameters, read from the concrete `Params<P>` extension.
    pub count: fn(&dyn Extension, &dyn Plugin) -> usize,
    /// Descriptor at `index`, borrowed from the plugin.
    pub get: for<'p> fn(&'p dyn Extension, &'p dyn Plugin, usize) -> Option<&'p Param>,
    /// Main-thread write; converts handled by the caller.
    pub set: fn(&mut dyn Plugin, usize, f64) -> bool,
}

/// Erased audio-port accessors.
#[derive(Clone)]
pub struct Vst3AudioPorts {
    /// Number of ports in a direction.
    pub count: fn(&dyn Extension, &dyn Plugin, PortDirection) -> usize,
    /// Descriptor for a port.
    pub get: for<'p> fn(
        &'p dyn Extension,
        &'p dyn Plugin,
        PortDirection,
        usize,
    ) -> Option<&'p AudioPortDescriptor>,
}

/// Erased static-latency accessor.
#[derive(Clone)]
pub struct Vst3Latency {
    /// Latency in samples.
    pub get: fn(&dyn Extension, &dyn Plugin) -> u32,
}

/// Erased note-port accessors. Unused by the VST3 backend; present so the
/// shared `IntoPayload` bound is satisfied.
#[derive(Clone)]
pub struct Vst3NotePorts {
    /// Number of note ports in a direction.
    pub count: fn(&dyn Extension, &dyn Plugin, PortDirection) -> usize,
    /// Descriptor for a note port.
    pub get: for<'p> fn(
        &'p dyn Extension,
        &'p dyn Plugin,
        PortDirection,
        usize,
    ) -> Option<&'p NotePortDescriptor>,
}

/// Erased state accessors.
#[derive(Clone)]
pub struct Vst3State {
    /// Stream the plugin's state to the callback.
    pub save: fn(&dyn Extension, &dyn Plugin, &mut dyn FnMut(&[u8])),
    /// Restore state from bytes; returns whether it was accepted.
    pub load: fn(&dyn Extension, &mut dyn Plugin, &[u8]) -> bool,
}
