use std::any::Any;

use doze_common::identifier::StrongIdentifier;

use crate::plugin::Plugin;

/// Audio port discovery (host→plugin).
pub mod audio_ports;
/// Runtime audio port activation/deactivation.
pub mod audio_ports_activation;
/// Host-facing GUI contract.
pub mod gui;
/// Processing latency reporting.
pub mod latency;
/// Note/MIDI port discovery.
pub mod note_ports;
/// Automatable parameter management.
pub mod params;
/// Render mode hints (offline/realtime).
pub mod render;
/// Plugin state save/restore.
pub mod state;
/// State save/restore with a serialization context.
pub mod state_context;
/// Audio tail reporting (post-silence frames).
pub mod tail;

/// An optional capability a plugin can expose to the host.
pub trait Extension: Any + Send + Sync {
    /// Optionally expose this extension's identifiers for registry discovery.
    fn as_registry_source(&self) -> Option<&dyn RegistrySource> {
        None
    }
}

/// Downcast helper bridging an extension's erased plugin reference to its
/// concrete `P`. Implemented per extension so each extension knows its plugin
/// type at compile time.
pub trait PluginAccess<P: Plugin> {
    /// Downcast the erased plugin to `P`.
    fn get(plugin: &dyn Plugin) -> &P {
        (plugin as &dyn Any)
            .downcast_ref()
            .expect("extension does not match plugin")
    }
    /// Downcast the erased plugin to `P`, mutably.
    fn get_mut(plugin: &mut dyn Plugin) -> &mut P {
        (plugin as &mut dyn Any)
            .downcast_mut()
            .expect("extension does not match plugin")
    }
}

/// An extension that enumerates the identifiers it declares (ports, params, …).
pub trait RegistrySource: Extension {
    /// Collects this extension's declared identifiers.
    fn identifiers(&self, plugin: &dyn Plugin) -> Vec<StrongIdentifier>;
}

/// The backend-specific bridge an extension converts into. Each plugin format
/// (CLAP, VST3) defines its own `Bridge` with that format's payload types.
pub trait Bridge: Sized {
    /// The backend-specific payload an extension converts into.
    type Payload;

    /// Wraps an extension into this bridge's payload form.
    fn wrap<E>(extension: E) -> Self
    where
        E: Extension + IntoPayload<Self>;

    /// Borrows the wrapped extension.
    fn extension(&self) -> &dyn Extension;

    /// Downcasts the wrapped extension to `E`.
    fn get<E: Extension>(&self) -> Option<&E> {
        (self.extension() as &dyn Any).downcast_ref()
    }
}

/// Backend-side conversion from an extension type to the backend's payload.
///
/// Implemented in each backend for the extensions it supports. An unsupported
/// extension fails to compile with a missing `IntoPayload` impl instead of
/// silently exposing nothing.
pub trait IntoPayload<B: Bridge> {
    /// The backend payload for this extension.
    fn payload() -> B::Payload;
}
