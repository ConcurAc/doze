use std::{ffi::c_void, marker::PhantomData};

use clap_sys::{
    ext::state::{CLAP_EXT_STATE, clap_plugin_state},
    plugin::clap_plugin,
    stream::{clap_istream, clap_ostream},
};

use doze_common::identifier::WeakIdentifier;
use doze_plugin::{
    extensions::{IntoPayload, PluginAccess, state::State},
    plugin::Plugin,
};

use crate::{
    extensions::{ClapBridge, ClapExtensionDescriptor, ClapExtensions},
    plugin::ClapPluginWrapper,
};

impl<P: Plugin> IntoPayload<ClapBridge> for State<P> {
    fn payload() -> ClapExtensions {
        ClapState::<P>::CLAP_EXTENSION
    }
}

struct ClapState<P: Plugin>(PhantomData<P>);

impl<P: Plugin> ClapState<P> {
    const CLAP_EXTENSION: ClapExtensions = &[ClapExtensionDescriptor {
        id: WeakIdentifier::from_cstr(CLAP_EXT_STATE),
        vtable: &clap_plugin_state {
            save: Some(Self::save),
            load: Some(Self::load),
        } as *const _ as *const c_void,
    }];
}

impl<P: Plugin> ClapState<P> {
    /// `clap_plugin_state.save` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `stream` must be a valid `clap_ostream` for the call's duration.
    unsafe extern "C" fn save(clap_plugin: *const clap_plugin, stream: *const clap_ostream) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return false;
        };
        let Some(state) = wrapper.extensions.get::<State<P>>() else {
            return false;
        };

        let mut ok = true;
        let mut write_bytes = |chunk: &[u8]| {
            // SAFETY: `stream` is valid per the caller contract; `write_chunk`
            // guards null.
            if ok && !(unsafe { write_chunk(stream, chunk) }) {
                ok = false;
            }
        };
        (state.save)(State::<P>::get(wrapper.plugin.as_ref()), &mut write_bytes);
        ok
    }

    /// `clap_plugin_state.load` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `stream` must be a valid `clap_istream` for the call's duration.
    unsafe extern "C" fn load(clap_plugin: *const clap_plugin, stream: *const clap_istream) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(state) = wrapper.extensions.get::<State<P>>() else {
            return false;
        };
        // SAFETY: `stream` is valid per the caller contract; `read_stream`
        // guards null.
        let Some(bytes) = (unsafe { read_stream(stream) }) else {
            return false;
        };

        let host = wrapper.host;
        let loaded = (state.load)(State::<P>::get_mut(wrapper.plugin.as_mut()), &bytes);
        if loaded {
            // SAFETY: `host` is the live host pointer stored at construction.
            unsafe { crate::plugin::notify_params_changed(host) };
        }
        loaded
    }
}

/// Write one chunk to a CLAP ostream. `false` on a short write or bad stream.
///
/// # Safety
/// `stream` must be null or a valid `clap_ostream` whose `write` callback obeys
/// the CLAP stream contract; `chunk` must point to `chunk.len()` valid bytes.
pub(crate) unsafe fn write_chunk(stream: *const clap_ostream, chunk: &[u8]) -> bool {
    // SAFETY: `stream` is null or valid per the caller contract; `as_ref`
    // handles null.
    let Some(stream) = (unsafe { stream.as_ref() }) else {
        return false;
    };
    let Some(write) = stream.write else {
        return false;
    };
    // SAFETY: `write` is the stream's callback; `chunk` is valid for its length.
    let written = unsafe { write(stream, chunk.as_ptr() as *const c_void, chunk.len() as u64) };
    written == chunk.len() as i64
}

/// Read an entire CLAP istream into a buffer. Empty input is valid state input.
///
/// # Safety
/// `stream` must be null or a valid `clap_istream` whose `read` callback obeys
/// the CLAP stream contract.
pub(crate) unsafe fn read_stream(stream: *const clap_istream) -> Option<Vec<u8>> {
    // SAFETY: `stream` is null or valid per the caller contract; `as_ref`
    // handles null.
    let stream = unsafe { stream.as_ref() }?;
    let read = stream.read?;
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        // SAFETY: `read` is the stream's callback; `chunk` is a valid, writable
        // buffer of the given length.
        let n = unsafe { read(stream, chunk.as_mut_ptr() as *mut c_void, chunk.len() as u64) };
        if n < 0 {
            return None;
        }
        if n == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..n as usize]);
    }
    Some(out)
}
