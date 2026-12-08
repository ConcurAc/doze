use std::{ffi::c_void, marker::PhantomData};

use clap_sys::{
    ext::tail::{CLAP_EXT_TAIL, clap_plugin_tail},
    plugin::clap_plugin,
};

use doze_common::identifier::WeakIdentifier;
use doze_plugin::{
    extensions::{IntoPayload, PluginAccess, tail::Tail},
    plugin::Plugin,
};

use crate::{
    extensions::{ClapBridge, ClapExtensionDescriptor, ClapExtensions},
    plugin::ClapPluginWrapper,
};

impl<P: Plugin> IntoPayload<ClapBridge> for Tail<P> {
    fn payload() -> ClapExtensions {
        ClapTail::<P>::CLAP_EXTENSION
    }
}

struct ClapTail<P: Plugin>(PhantomData<P>);

impl<P: Plugin> ClapTail<P> {
    const CLAP_EXTENSION: ClapExtensions = &[ClapExtensionDescriptor {
        id: WeakIdentifier::from_cstr(CLAP_EXT_TAIL),
        vtable: &clap_plugin_tail {
            get: Some(Self::get),
        } as *const _ as *const c_void,
    }];
}

impl<P: Plugin> ClapTail<P> {
    /// `clap_plugin_tail.get` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn get(clap_plugin: *const clap_plugin) -> u32 {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return 0;
        };
        let Some(tail) = wrapper.extensions.get::<Tail<P>>() else {
            return 0;
        };
        (tail.get)(Tail::<P>::get(wrapper.plugin.as_ref()))
    }
}
