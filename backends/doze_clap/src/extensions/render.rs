use std::{ffi::c_void, marker::PhantomData};

use clap_sys::{
    ext::render::{
        CLAP_EXT_RENDER, CLAP_RENDER_OFFLINE, CLAP_RENDER_REALTIME, clap_plugin_render,
        clap_plugin_render_mode,
    },
    plugin::clap_plugin,
};

use doze_common::identifier::WeakIdentifier;
use doze_plugin::{
    extensions::{
        IntoPayload, PluginAccess,
        render::{Render, RenderMode},
    },
    plugin::Plugin,
};

use crate::{
    extensions::{ClapBridge, ClapExtensionDescriptor, ClapExtensions},
    plugin::ClapPluginWrapper,
};

impl<P: Plugin> IntoPayload<ClapBridge> for Render<P> {
    fn payload() -> ClapExtensions {
        ClapRender::<P>::CLAP_EXTENSION
    }
}

struct ClapRender<P: Plugin>(PhantomData<P>);

impl<P: Plugin> ClapRender<P> {
    const CLAP_EXTENSION: ClapExtensions = &[ClapExtensionDescriptor {
        id: WeakIdentifier::from_cstr(CLAP_EXT_RENDER),
        vtable: &clap_plugin_render {
            has_hard_realtime_requirement: Some(Self::hard_realtime),
            set: Some(Self::set),
        } as *const _ as *const c_void,
    }];
}

impl<P: Plugin> ClapRender<P> {
    /// `clap_plugin_render.has_hard_realtime_requirement` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn hard_realtime(clap_plugin: *const clap_plugin) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return false;
        };
        let Some(render) = wrapper.extensions.get::<Render<P>>() else {
            return false;
        };
        (render.hard_realtime)(Render::<P>::get(wrapper.plugin.as_ref()))
    }

    /// `clap_plugin_render.set` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn set(
        clap_plugin: *const clap_plugin,
        mode: clap_plugin_render_mode,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(render) = wrapper.extensions.get::<Render<P>>() else {
            return false;
        };
        let mode = match mode {
            CLAP_RENDER_OFFLINE => RenderMode::Offline,
            CLAP_RENDER_REALTIME => RenderMode::Realtime,
            _ => return false,
        };
        (render.set)(Render::<P>::get_mut(wrapper.plugin.as_mut()), mode)
    }
}
