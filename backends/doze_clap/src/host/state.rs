//! Host-side view of a CLAP plugin's `clap.state` extension.
//!
//! The extension serializes through `clap_ostream`/`clap_istream`; this module
//! backs them with a growable byte buffer and an in-memory reader.

use std::ffi::c_void;
use std::sync::Arc;

use clap_sys::{
    ext::state::{CLAP_EXT_STATE, clap_plugin_state},
    plugin::clap_plugin,
    stream::{clap_istream, clap_ostream},
};
use doze_host::HostState;

use super::instance::ClapPlugin;

/// `clap.state` accessor for one plugin instance.
pub struct ClapState {
    plugin: *const clap_plugin,
    state: clap_plugin_state,
    // Keeps the plugin object (and its library) alive for this handle.
    _plugin: Arc<ClapPlugin>,
}

// SAFETY: like `ClapParams`, this only holds a raw pointer kept valid by the
// owning instance; sending it does not move the plugin.
unsafe impl Send for ClapState {}

impl ClapState {
    /// Wrap `inner`'s `clap.state` vtable, or `None` when absent.
    ///
    /// # Safety
    /// `inner` must own a valid, live `clap_plugin`.
    pub(crate) unsafe fn new(inner: Arc<ClapPlugin>) -> Option<Self> {
        let plugin = inner.plugin();
        let plugin_ref = unsafe { &*plugin };
        let get_extension = plugin_ref.get_extension?;
        // SAFETY: `get_extension` is the plugin callback and `plugin` is valid.
        let ext = unsafe { get_extension(plugin, CLAP_EXT_STATE.as_ptr()) };
        if ext.is_null() {
            return None;
        }
        // SAFETY: a non-null result points to a valid `clap_plugin_state`.
        let state = unsafe { *(ext as *const clap_plugin_state) };
        Some(Self {
            plugin,
            state,
            _plugin: inner,
        })
    }
}

unsafe extern "C" fn stream_write(
    stream: *const clap_ostream,
    buffer: *const c_void,
    size: u64,
) -> i64 {
    // SAFETY: the plugin passes the stream it was handed, whose `ctx` is a
    // live `Vec<u8>` for the duration of the `save` call.
    let out = unsafe { &mut *((*stream).ctx as *mut Vec<u8>) };
    // SAFETY: the plugin guarantees `size` readable bytes at `buffer`.
    let data = unsafe { std::slice::from_raw_parts(buffer as *const u8, size as usize) };
    out.extend_from_slice(data);
    size as i64
}

/// Reader state handed to the plugin through `clap_istream::ctx`.
struct InStream {
    data: Vec<u8>,
    pos: usize,
}

unsafe extern "C" fn stream_read(
    stream: *const clap_istream,
    buffer: *mut c_void,
    size: u64,
) -> i64 {
    // SAFETY: the plugin passes the stream it was handed, whose `ctx` is a
    // live `InStream` for the duration of the `load` call.
    let input = unsafe { &mut *((*stream).ctx as *mut InStream) };
    let remaining = input.data.len() - input.pos;
    let n = (size as usize).min(remaining);
    // SAFETY: `buffer` has room for `size` bytes and `n <= size`.
    unsafe {
        std::ptr::copy_nonoverlapping(input.data[input.pos..].as_ptr(), buffer as *mut u8, n);
    }
    input.pos += n;
    n as i64
}

impl HostState for ClapState {
    fn save(&self) -> Option<Vec<u8>> {
        let save = self.state.save?;
        let mut bytes = Vec::new();
        let stream = clap_ostream {
            ctx: &mut bytes as *mut Vec<u8> as *mut c_void,
            write: Some(stream_write),
        };
        // SAFETY: `save` is the plugin callback, `self.plugin` is valid, and
        // `stream` outlives the call.
        if unsafe { save(self.plugin, &stream) } {
            Some(bytes)
        } else {
            None
        }
    }

    fn load(&self, data: &[u8]) -> bool {
        let Some(load) = self.state.load else {
            return false;
        };
        let mut input = InStream {
            data: data.to_vec(),
            pos: 0,
        };
        let stream = clap_istream {
            ctx: &mut input as *mut InStream as *mut c_void,
            read: Some(stream_read),
        };
        // SAFETY: `load` is the plugin callback, `self.plugin` is valid, and
        // `stream` outlives the call.
        unsafe { load(self.plugin, &stream) }
    }
}
