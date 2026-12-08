use std::{
    ffi::{CStr, c_char, c_void},
    ptr::null,
};

use clap_sys::{
    ext::params::{CLAP_EXT_PARAMS, CLAP_PARAM_RESCAN_VALUES, clap_host_params},
    host::clap_host,
    plugin::clap_plugin,
    process::{CLAP_PROCESS_ERROR, clap_process, clap_process_status},
};

use doze_common::{collections::HashMap, identifier::WeakIdentifier};
use doze_plugin::{
    factory::plugin::PluginDefinition,
    plugin::{Entity, EntityRegistry, ExtensionRegistry, Plugin},
    process::Process,
};

use crate::{
    Clap, ClapId,
    events::{ClapEventSender, iter::ClapHostEventIter, transport::clap_transport_to_host_event},
    process::{ClapAudioBus, status_to_clap},
};

/// CLAP plugin metadata and feature mapping helpers.
pub mod descriptor;
/// CLAP feature-string mapping.
pub mod feature;

/// The per-instance state pointed to by `clap_plugin.plugin_data`.
pub struct ClapPluginWrapper {
    /// The boxed doze plugin.
    pub plugin: Box<dyn Plugin>,
    /// The plugin's extensions, indexed for lookup.
    pub extensions: ExtensionRegistry<Clap>,
    /// Registry mapping CLAP ids to extension/param indices.
    pub entities: EntityRegistry<ClapId>,
    /// The host pointer supplied by CLAP; valid for the instance's lifetime.
    pub host: *const clap_host,

    vtables: HashMap<WeakIdentifier<'static>, *const c_void>,
}

impl ClapPluginWrapper {
    /// Builds a wrapper from a plugin instance and its definition.
    pub fn new(
        plugin: Box<dyn Plugin>,
        definition: &PluginDefinition<Clap>,
        host: *const clap_host,
    ) -> Self {
        let extensions = definition.extensions.iter().cloned().collect();

        let entities = definition
            .extensions
            .iter()
            .filter_map(|e| e.extension.as_registry_source())
            .map(|c| c.identifiers(plugin.as_ref()).into_iter().enumerate())
            .flatten()
            .map(|(index, identifier)| {
                (identifier.downgrade().into(), Entity { index })
            })
            .collect();

        let vtables = definition
            .extensions
            .iter()
            .map(|c| c.payload.iter())
            .flatten()
            .map(|c| (c.id, c.vtable))
            .collect();

        Self {
            plugin,
            extensions,
            entities,
            host,

            vtables,
        }
    }

    /// Recover a shared reference to the wrapper from a raw `clap_plugin`.
    ///
    /// # Safety
    /// `plugin` must be null or a valid, live `clap_plugin` created by this
    /// crate whose `plugin_data` points to a live `ClapPluginWrapper`.
    pub unsafe fn from_raw<'a>(plugin: *const clap_plugin) -> Option<&'a Self> {
        // SAFETY: `plugin` is null or valid per the caller contract; `as_ref`
        // handles null, and `plugin_data` points to a live wrapper.
        unsafe { (plugin.as_ref()?.plugin_data as *const Self).as_ref() }
    }

    /// Recover an exclusive reference to the wrapper from a raw `clap_plugin`.
    ///
    /// # Safety
    /// `plugin` must be null or a valid, live `clap_plugin` created by this
    /// crate whose `plugin_data` points to a live `ClapPluginWrapper`, and no
    /// other reference to it may be aliased for `'a`.
    pub unsafe fn from_raw_mut<'a>(plugin: *const clap_plugin) -> Option<&'a mut Self> {
        // SAFETY: `plugin` is null or valid per the caller contract; `as_ref`
        // handles null, and `plugin_data` points to a live, uniquely-borrowed
        // wrapper.
        unsafe { (plugin.as_ref()?.plugin_data as *mut Self).as_mut() }
    }
}

/// Namespace holding the CLAP `clap_plugin` vtable callbacks.
pub struct ClapPluginExtern;

impl ClapPluginExtern {
    /// `clap_plugin.init` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    pub unsafe extern "C" fn init(clap_plugin: *const clap_plugin) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };

        wrapper.plugin.init();

        return true;
    }

    /// `clap_plugin.destroy` callback; frees the wrapper and plugin.
    ///
    /// # Safety
    /// `clap_plugin` must be null or the unique boxed pointer returned by
    /// `create_plugin`; it must not be used after this call.
    pub unsafe extern "C" fn destroy(clap_plugin: *const clap_plugin) {
        if clap_plugin.is_null() {
            return;
        }

        // SAFETY: per the caller contract `clap_plugin` is the unique boxed
        // pointer handed out by `create_plugin`.
        let clap_plugin = unsafe { Box::from_raw(clap_plugin as *mut clap_plugin) };

        if clap_plugin.plugin_data.is_null() {
            return;
        }

        // SAFETY: `plugin_data` was boxed in `create_plugin` and is freed once.
        drop(unsafe { Box::from_raw(clap_plugin.plugin_data as *mut ClapPluginWrapper) });
    }

    /// `clap_plugin.activate` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    pub unsafe extern "C" fn activate(
        clap_plugin: *const clap_plugin,
        sample_rate: f64,
        min_frames_count: u32,
        max_frames_count: u32,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };

        wrapper
            .plugin
            .activate(sample_rate, min_frames_count, max_frames_count)
    }

    /// `clap_plugin.deactivate` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    pub unsafe extern "C" fn deactivate(clap_plugin: *const clap_plugin) {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return;
        };

        wrapper.plugin.deactivate();
    }

    /// `clap_plugin.start_processing` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    pub unsafe extern "C" fn start_processing(clap_plugin: *const clap_plugin) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };

        wrapper.plugin.start_processing()
    }

    /// `clap_plugin.stop_processing` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    pub unsafe extern "C" fn stop_processing(clap_plugin: *const clap_plugin) {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return;
        };

        wrapper.plugin.stop_processing();
    }

    /// `clap_plugin.reset` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    pub unsafe extern "C" fn reset(clap_plugin: *const clap_plugin) {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return;
        };

        wrapper.plugin.reset();
    }

    /// `clap_plugin.process` callback; translates the CLAP process struct.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `clap_process` must be null or a valid process struct whose buffers and
    /// event lists obey the CLAP contract for the call's duration.
    pub unsafe extern "C" fn process(
        clap_plugin: *const clap_plugin,
        clap_process: *const clap_process,
    ) -> clap_process_status {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return CLAP_PROCESS_ERROR;
        };

        // SAFETY: `clap_process` is null or valid per the caller contract.
        let Some(clap_process) = (unsafe { clap_process.as_ref() }) else {
            return CLAP_PROCESS_ERROR;
        };

        // SAFETY: `in_events` is null or a valid event list and `wrapper.entities`
        // outlives the iterator.
        let Some(events) = (unsafe {
            clap_process
                .in_events
                .as_ref()
                .and_then(|i| ClapHostEventIter::new(i, &wrapper.entities))
        }) else {
            return CLAP_PROCESS_ERROR;
        };

        // SAFETY: `out_events` is null or a valid output-event list.
        let Some(mut sender) = (unsafe {
            clap_process
                .out_events
                .as_ref()
                .and_then(|o| ClapEventSender::new(o))
        }) else {
            return CLAP_PROCESS_ERROR;
        };

        // SAFETY: `transport` is null or a valid transport struct.
        let transport =
            unsafe { clap_process.transport.as_ref() }.map(clap_transport_to_host_event);
        let mut events = transport.into_iter().chain(events);

        let frames = clap_process.frames_count as usize;
        // SAFETY: audio buffer pointers/counts obey the CLAP process contract.
        let audio_inputs = ClapAudioBus::new(
            clap_process.audio_inputs,
            clap_process.audio_inputs_count,
            frames,
        );
        // SAFETY: audio buffer pointers/counts obey the CLAP process contract.
        let audio_outputs = ClapAudioBus::new(
            clap_process.audio_outputs,
            clap_process.audio_outputs_count,
            frames,
        );

        status_to_clap(wrapper.plugin.process(Process {
            frames,
            steady_time: clap_process.steady_time,
            audio_inputs: &audio_inputs,
            audio_outputs: &audio_outputs,
            events: &mut events,
            sender: &mut sender,
        }))
    }

    /// `clap_plugin.get_extension` callback; resolves an extension vtable by id.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `id` must be null or a valid NUL-terminated C string.
    pub unsafe extern "C" fn get_extension(
        clap_plugin: *const clap_plugin,
        id: *const c_char,
    ) -> *const c_void {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return null();
        };

        if id.is_null() {
            return null();
        }
        // SAFETY: `id` is non-null and a valid NUL-terminated string per the
        // caller contract.
        let id = unsafe { CStr::from_ptr(id) };

        wrapper
            .vtables
            .get(&WeakIdentifier::from(id))
            .map(|&r| r as *const _ as *const c_void)
            .unwrap_or_else(null)
    }

    /// `clap_plugin.on_main_thread` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    pub unsafe extern "C" fn on_main_thread(clap_plugin: *const clap_plugin) {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return;
        };

        wrapper.plugin.on_main_thread();
    }
}

/// Ask the host to re-read parameter values (e.g. after loading state).
///
/// # Safety
/// `host` must be null or a valid `clap_host` that remains valid for the call.
pub(crate) unsafe fn notify_params_changed(host: *const clap_host) {
    // SAFETY: `host` is null or valid per the caller contract.
    let Some(host_ref) = (unsafe { host.as_ref() }) else {
        return;
    };
    let Some(get_extension) = host_ref.get_extension else {
        return;
    };
    // SAFETY: `get_extension` is a host callback; `CLAP_EXT_PARAMS` is a static
    // NUL-terminated string.
    let ext = unsafe { get_extension(host, CLAP_EXT_PARAMS.as_ptr()) };
    // SAFETY: a non-null result points to a valid `clap_host_params` vtable.
    let Some(params) = (unsafe { (ext as *const clap_host_params).as_ref() }) else {
        return;
    };
    if let Some(rescan) = params.rescan {
        // SAFETY: `rescan` is the host callback; `host` is valid.
        unsafe { rescan(host, CLAP_PARAM_RESCAN_VALUES) };
    }
}
