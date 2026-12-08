use std::{
    ffi::{CStr, c_char, c_void},
    ptr::null,
};

use clap_sys::factory::plugin_factory::CLAP_PLUGIN_FACTORY_ID;

use plugin::CLAP_PLUGIN_FACTORY;

/// CLAP plugin-factory construction and `extern "C"` callbacks.
pub mod plugin;

/// `clap_entry.get_factory` callback: resolves a factory id to the global
/// factory, if it matches.
///
/// # Safety
/// `factory_id` must be null or a valid NUL-terminated C string; the returned
/// pointer is valid for the process lifetime.
pub unsafe extern "C" fn get_factory(factory_id: *const c_char) -> *const c_void {
    if factory_id.is_null() {
        return null();
    }
    // SAFETY: `factory_id` is non-null and a valid NUL-terminated string per the
    // caller contract.
    let id = unsafe { CStr::from_ptr(factory_id) };

    match id {
        id if id == CLAP_PLUGIN_FACTORY_ID => CLAP_PLUGIN_FACTORY.data_ptr() as *const c_void,
        _ => null(),
    }
}
