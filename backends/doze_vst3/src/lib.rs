//! VST3 backend: export plugins and (with `host`) load and drive VST3 plugins.

#[cfg(feature = "plugin")]
use doze_plugin::PluginApi;

#[cfg(feature = "plugin")]
use crate::extensions::Vst3Bridge;

/// Re-export of the format-neutral plugin API.
#[cfg(feature = "plugin")]
pub use doze_plugin;
/// Re-export of the raw `vst3` bindings.
pub use vst3;

/// VST3 process-event translation.
#[cfg(feature = "plugin")]
pub mod events;
/// Extension mapping from the shared plugin API to VST3 payloads.
#[cfg(feature = "plugin")]
pub mod extensions;
/// VST3 plugin factory (class discovery and instantiation).
#[cfg(feature = "plugin")]
pub mod factory;
/// Host-side loading and rendering of VST3 plugins.
#[cfg(feature = "host")]
pub mod host;
/// VST3 component/controller implementation.
#[cfg(feature = "plugin")]
pub mod plugin;
/// VST3 process-data translation.
#[cfg(feature = "plugin")]
pub mod process;

/// Stable VST3 parameter identifier.
#[cfg(feature = "plugin")]
pub use plugin::Vst3ParamId;

/// Marker type naming the VST3 plugin standard.
#[derive(Clone)]
pub struct Vst3;

#[cfg(feature = "plugin")]
impl PluginApi for Vst3 {
    type Extension = Vst3Bridge;
}

/// Exports a doze entry point as a VST3 shared library.
///
/// Generates the platform module hooks and `GetPluginFactory` expected by a
/// VST3 host.
#[cfg(feature = "plugin")]
#[macro_export]
macro_rules! export {
    ($entry:ty) => {
        mod vst3_export {
            use super::*;

            use $crate::{
                Vst3,
                doze_plugin::{
                    Entry,
                    factory::plugin::PluginFactoryBuilder,
                },
                vst3::{
                    ComPtr, ComWrapper,
                    Steinberg::{FUnknown, IPluginFactory},
                },
            };

            static FACTORY: std::sync::Mutex<Option<PluginFactoryBuilder<Vst3>>> =
                std::sync::Mutex::new(None);

            fn lock() -> std::sync::MutexGuard<'static, Option<PluginFactoryBuilder<Vst3>>> {
                FACTORY.lock().unwrap_or_else(|error| error.into_inner())
            }

            #[unsafe(no_mangle)]
            extern "system" fn ModuleEntry(_library_handle: *mut std::ffi::c_void) -> bool {
                let Some(builder) = <$entry as Entry<Vst3>>::init(None) else {
                    return false;
                };
                *lock() = Some(builder);
                true
            }

            #[unsafe(no_mangle)]
            extern "system" fn ModuleExit() {
                <$entry as Entry<Vst3>>::deinit();
                *lock() = None;
            }

            #[unsafe(no_mangle)]
            extern "system" fn GetPluginFactory() -> *mut IPluginFactory {
                let builder = lock().clone().unwrap_or_else(PluginFactoryBuilder::new);
                ComWrapper::new($crate::factory::Vst3Factory::from(builder))
                    .to_com_ptr::<IPluginFactory>()
                    .map(ComPtr::into_raw)
                    .unwrap_or(std::ptr::null_mut())
            }
        }
    };
}
