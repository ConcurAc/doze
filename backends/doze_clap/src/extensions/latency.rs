use std::{ffi::c_void, marker::PhantomData};

use clap_sys::{
    ext::latency::{CLAP_EXT_LATENCY, clap_plugin_latency},
    plugin::clap_plugin,
};

use doze_common::identifier::WeakIdentifier;
use doze_plugin::{
    extensions::{IntoPayload, PluginAccess, latency::Latency},
    plugin::Plugin,
};

use crate::{
    extensions::{ClapBridge, ClapExtensionDescriptor, ClapExtensions},
    plugin::ClapPluginWrapper,
};

impl<P: Plugin> IntoPayload<ClapBridge> for Latency<P> {
    fn payload() -> ClapExtensions {
        ClapLatency::<P>::CLAP_EXTENSION
    }
}

struct ClapLatency<P: Plugin>(PhantomData<P>);

impl<P: Plugin> ClapLatency<P> {
    const CLAP_EXTENSION: ClapExtensions = &[ClapExtensionDescriptor {
        id: WeakIdentifier::from_cstr(CLAP_EXT_LATENCY),
        vtable: &clap_plugin_latency {
            get: Some(Self::get),
        } as *const _ as *const c_void,
    }];
}

impl<P: Plugin> ClapLatency<P> {
    /// `clap_plugin_latency.get` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn get(clap_plugin: *const clap_plugin) -> u32 {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return 0;
        };

        let Some(latency) = wrapper.extensions.get::<Latency<P>>() else {
            return 0;
        };

        let plugin = Latency::<P>::get(wrapper.plugin.as_ref());

        (latency.get)(plugin)
    }
}
