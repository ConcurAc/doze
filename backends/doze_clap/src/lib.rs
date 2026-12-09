//! CLAP backend: adapts the format-neutral `doze_plugin` contracts to the CLAP
//! C ABI, and (feature `host`) hosts CLAP plugins from a doze graph.

use doze_common::identifier::IdentifierHash;
#[cfg(feature = "plugin")]
use doze_plugin::PluginApi;

#[cfg(feature = "plugin")]
use crate::extensions::ClapBridge;

/// Re-export of the raw `clap-sys` bindings.
pub use clap_sys;

/// Re-export of `doze_plugin` for entry-point macros.
#[cfg(feature = "plugin")]
pub use doze_plugin;

/// CLAP event encoding/decoding.
#[cfg(feature = "plugin")]
pub mod events;
/// Plugin-side CLAP adapters for each doze extension.
#[cfg(feature = "plugin")]
pub mod extensions;
/// CLAP plugin factory assembly.
#[cfg(feature = "plugin")]
pub mod factory;
/// Host-side CLAP loading/instancing (feature `host`).
#[cfg(feature = "host")]
pub mod host;
/// CLAP plugin wrapper and descriptor mapping.
#[cfg(feature = "plugin")]
pub mod plugin;
/// CLAP `process` bridge.
#[cfg(feature = "plugin")]
pub mod process;

/// Marker type naming the CLAP plugin standard.
#[derive(Clone)]
pub struct Clap;

#[cfg(feature = "plugin")]
impl PluginApi for Clap {
    type Extension = ClapBridge;
}

/// A CLAP plugin id: a 32-bit hash of the plugin's string identifier.
pub type ClapId = IdentifierHash<u32>;

/// Exports a doze entry point as a CLAP shared library.
///
/// Generates the `clap_entry` symbol and the plugin factory callback CLAP
/// hosts expect.
#[cfg(feature = "plugin")]
#[macro_export]
macro_rules! export {
    ($entry:ty) => {
        mod clap {
            use super::*;

            use $crate::{
                Clap,
                factory::{get_factory, plugin::CLAP_PLUGIN_FACTORY},
            };

            use $crate::doze_plugin::Entry;

            use $crate::clap_sys::{
                entry::clap_plugin_entry,
                factory::{
                    plugin_factory::CLAP_PLUGIN_FACTORY_ID,
                    preset_discovery::{
                        CLAP_PRESET_DISCOVERY_FACTORY_ID, CLAP_PRESET_DISCOVERY_FACTORY_ID_COMPAT,
                    },
                },
                version::CLAP_VERSION,
            };

            use std::{
                ffi::{CStr, c_char, c_void},
                path::PathBuf,
                ptr::null,
            };

            /// CLAP entry `init` callback; builds the plugin factory.
            ///
            /// # Safety
            /// Called by the CLAP host: `plugin_path` must be null or a valid
            /// NUL-terminated C string.
            pub unsafe extern "C" fn init(plugin_path: *const c_char) -> bool {
                let pathbuf = if plugin_path.is_null() {
                    None
                } else {
                    // SAFETY: `plugin_path` is non-null and a valid
                    // NUL-terminated string per the caller contract.
                    unsafe {
                        Some(PathBuf::from(
                            CStr::from_ptr(plugin_path).to_string_lossy().as_ref(),
                        ))
                    }
                };

                let path = pathbuf.as_ref().map(PathBuf::as_path);

                let Some(builder) = <$entry as Entry<$crate::Clap>>::init(path) else {
                    return false;
                };

                *CLAP_PLUGIN_FACTORY.lock() = Some(builder.into());

                true
            }

            /// CLAP entry `deinit` callback; drops the plugin factory.
            ///
            /// # Safety
            /// Called by the CLAP host; safe to call at any time after `init`.
            pub unsafe extern "C" fn deinit() {
                <$entry as Entry<$crate::Clap>>::deinit();
                *CLAP_PLUGIN_FACTORY.lock() = None;
            }

            #[allow(non_upper_case_globals)]
            #[unsafe(no_mangle)]
            #[used]
            pub static clap_entry: clap_plugin_entry = clap_plugin_entry {
                init: Some(init),
                deinit: Some(deinit),
                get_factory: Some(get_factory),
                clap_version: CLAP_VERSION,
            };
        }
    };
}
