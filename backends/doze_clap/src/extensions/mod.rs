use std::{ffi::c_void, sync::Arc};

use doze_common::identifier::WeakIdentifier;
use doze_plugin::extensions::{Bridge, Extension, IntoPayload};

/// CLAP audio-port discovery extension adapter.
pub mod audio_ports;
/// CLAP dynamic port-activation extension adapter.
pub mod audio_ports_activation;
/// CLAP GUI extension adapter.
pub mod gui;
/// CLAP latency extension adapter.
pub mod latency;
/// CLAP note-port discovery extension adapter.
pub mod note_ports;
/// CLAP params extension adapter.
pub mod params;
/// CLAP render extension adapter.
pub mod render;
/// CLAP state extension adapter.
pub mod state;
/// CLAP state-context extension adapter.
pub mod state_context;
/// CLAP tail extension adapter.
pub mod tail;

/// A list of CLAP extension descriptors a plugin exposes.
pub type ClapExtensions = &'static [ClapExtensionDescriptor];

/// Pairs an extension with the CLAP vtable list it produces.
#[derive(Clone)]
pub struct ClapBridge {
    /// The static CLAP extension table for the wrapped extension.
    pub payload: ClapExtensions,
    /// The erased extension, for registry/downcast access.
    pub extension: Arc<dyn Extension>,
}

impl Bridge for ClapBridge {
    type Payload = ClapExtensions;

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

/// One CLAP extension a plugin exposes: its id and vtable pointer.
pub struct ClapExtensionDescriptor {
    /// CLAP extension id (e.g. `clap.audio-ports`).
    pub id: WeakIdentifier<'static>,
    /// Pointer to the extension's vtable.
    pub vtable: *const c_void,
}

// SAFETY: the `*const c_void` vtable points at a vtable that is read-only and
// 'static, so sharing it across threads is sound.
unsafe impl Send for ClapExtensionDescriptor {}
// SAFETY: same as above; the vtable is immutable for the process lifetime.
unsafe impl Sync for ClapExtensionDescriptor {}
