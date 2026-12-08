use std::{ffi::c_void, marker::PhantomData};

use clap_sys::{
    ext::state_context::{
        CLAP_EXT_STATE_CONTEXT, CLAP_STATE_CONTEXT_FOR_DUPLICATE, CLAP_STATE_CONTEXT_FOR_PRESET,
        CLAP_STATE_CONTEXT_FOR_PROJECT, clap_plugin_state_context,
        clap_plugin_state_context_type,
    },
    plugin::clap_plugin,
    stream::{clap_istream, clap_ostream},
};

use doze_common::identifier::WeakIdentifier;
use doze_plugin::{
    extensions::{
        IntoPayload, PluginAccess,
        state_context::{StateContext, StateContextType},
    },
    plugin::Plugin,
};

use crate::{
    extensions::{
        ClapBridge, ClapExtensionDescriptor, ClapExtensions,
        state::{read_stream, write_chunk},
    },
    plugin::ClapPluginWrapper,
};

impl<P: Plugin> IntoPayload<ClapBridge> for StateContext<P> {
    fn payload() -> ClapExtensions {
        ClapStateContext::<P>::CLAP_EXTENSION
    }
}

struct ClapStateContext<P: Plugin>(PhantomData<P>);

impl<P: Plugin> ClapStateContext<P> {
    const CLAP_EXTENSION: ClapExtensions = &[ClapExtensionDescriptor {
        id: WeakIdentifier::from_cstr(CLAP_EXT_STATE_CONTEXT),
        vtable: &clap_plugin_state_context {
            save: Some(Self::save),
            load: Some(Self::load),
        } as *const _ as *const c_void,
    }];
}

fn context(context_type: clap_plugin_state_context_type) -> Option<StateContextType> {
    match context_type {
        CLAP_STATE_CONTEXT_FOR_PRESET => Some(StateContextType::Preset),
        CLAP_STATE_CONTEXT_FOR_DUPLICATE => Some(StateContextType::Duplicate),
        CLAP_STATE_CONTEXT_FOR_PROJECT => Some(StateContextType::Project),
        _ => None,
    }
}

impl<P: Plugin> ClapStateContext<P> {
    /// `clap_plugin_state_context.save` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `stream` must be a valid `clap_ostream` for the call's duration.
    unsafe extern "C" fn save(
        clap_plugin: *const clap_plugin,
        stream: *const clap_ostream,
        context_type: clap_plugin_state_context_type,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return false;
        };
        let Some(state) = wrapper.extensions.get::<StateContext<P>>() else {
            return false;
        };
        let Some(context) = context(context_type) else {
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
        (state.save)(
            StateContext::<P>::get(wrapper.plugin.as_ref()),
            &mut write_bytes,
            context,
        );
        ok
    }

    /// `clap_plugin_state_context.load` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `stream` must be a valid `clap_istream` for the call's duration.
    unsafe extern "C" fn load(
        clap_plugin: *const clap_plugin,
        stream: *const clap_istream,
        context_type: clap_plugin_state_context_type,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(state) = wrapper.extensions.get::<StateContext<P>>() else {
            return false;
        };
        let Some(context) = context(context_type) else {
            return false;
        };
        // SAFETY: `stream` is valid per the caller contract; `read_stream`
        // guards null.
        let Some(bytes) = (unsafe { read_stream(stream) }) else {
            return false;
        };

        let host = wrapper.host;
        let loaded = (state.load)(
            StateContext::<P>::get_mut(wrapper.plugin.as_mut()),
            &bytes,
            context,
        );
        if loaded {
            // SAFETY: `host` is the live host pointer stored at construction.
            unsafe { crate::plugin::notify_params_changed(host) };
        }
        loaded
    }
}
