//! Format-neutral audio plugin abstraction: the `Plugin` trait, extension
//! contracts (audio ports, params, GUI, state, …), and the factory/entry seam
//! that backend crates (`doze_clap`, `doze_vst3`) adapt to their host APIs.

use std::path::Path;

use crate::{extensions::Bridge, factory::plugin::PluginFactoryBuilder};

/// Host event types exchanged between the plugin and the host.
pub mod events;
/// Extension traits for optional plugin capabilities (audio ports, params, GUI, state, …).
pub mod extensions;
/// Plugin factory construction and builder API.
pub mod factory;
/// Toolkit-agnostic GUI seam ([`GuiBackend`]).
pub mod gui;
/// Core plugin lifecycle and registry types.
pub mod plugin;
/// Real-time audio processing types ([`Process`], [`Status`], [`AudioBuffer`]).
pub mod process;

/// Convenience re-exports of the crate's most commonly used types.
pub mod prelude {
    /// Re-export of the crate's public API for `use doze_plugin::prelude::*`.
    pub use crate::{
        Entry, PluginApi,
        events::{
            Event, EventFlags, HostEvent, HostMidiEvent, HostParamEvent, MidiNote, NoteContext,
            NoteExpression, PluginEvent, PluginMidiEvent, PluginParamEvent,
        },
        extensions::{IntoPayload, audio_ports::*, audio_ports_activation::*, gui::*, latency::*, note_ports::*, params::*, render::*, state::*, state_context::*, tail::*},
        gui::{EditSink, GuiBackend, GuiResizeHints, WindowApi, WindowHandle},
        factory::plugin::{PluginBuilder, PluginFactoryBuilder},
        plugin::{Plugin, PluginDescriptor, PluginFeature},
        process::{AudioBuffer, Process, SampleFormat, Status},
    };

    pub use std::path::Path;
}

/// Trait defining the plugin API for a given audio plugin standard (e.g., CLAP).
///
/// Implement this to create an adapter for a new plugin format.
/// The associated type specifies which extensions are available in that standard.
pub trait PluginApi {
    /// The extension bridge type for this plugin standard.
    type Extension: Bridge + Clone;
}

/// Entry point for plugin discovery and initialization.
///
/// Implement this trait in your plugin binary and use the `export!` macro
/// to expose your plugin to the host. The host will call `init()` when loading the plugin,
/// and `deinit()` when unloading.
///
/// `A` names the plugin standard this entry targets, so the backend can
/// resolve which extensions it carries at compile time. The trait is generic
/// over `A` so one entry type can target several backends at once:
/// `impl Entry<Clap> for Foo` and `impl Entry<Vst3> for Foo`.
pub trait Entry<A: PluginApi> {
    /// Initialize the plugin factory (called once on library load).
    ///
    /// # Arguments
    /// - `path`: Optional path to the plugin library file
    ///
    /// # Returns
    /// - `Some(factory)`: Plugin factory ready for instantiation
    /// - `None`: Plugin initialization failed
    fn init(path: Option<&Path>) -> Option<PluginFactoryBuilder<A>>;

    /// Deinitialize the plugin factory (called on library unload).
    fn deinit() {}
}
