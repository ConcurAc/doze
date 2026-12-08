use std::{
    ffi::{CStr, c_char, c_void},
    ptr::null,
};

use clap_sys::{factory::plugin_factory::clap_plugin_factory, host::*, plugin::*};

use parking_lot::Mutex;

use doze_plugin::factory::plugin::{PluginDefinition, PluginFactoryBuilder};

use crate::{
    Clap,
    plugin::{ClapPluginExtern, ClapPluginWrapper, descriptor::ClapPluginDescriptor},
};

/// The CLAP plugin-factory vtable pointing at the `extern "C"` callbacks below.
pub const CLAP_PLUGIN_FACTORY_VTABLE: clap_plugin_factory = clap_plugin_factory {
    get_plugin_count: Some(get_plugin_count),
    get_plugin_descriptor: Some(get_plugin_descriptor),
    create_plugin: Some(create_plugin),
};

/// The process-global CLAP plugin factory, installed by the entry point.
pub static CLAP_PLUGIN_FACTORY: Mutex<Option<ClapPluginFactory>> = Mutex::new(None);

/// Backing store for [`CLAP_PLUGIN_FACTORY_VTABLE`]: the vtable plus the plugin
/// definitions it serves. Cast to/from `*const clap_plugin_factory`.
#[repr(C)]
pub struct ClapPluginFactory {
    vtable: clap_plugin_factory,
    definitions: Vec<ClapPluginDefinition>,
}

struct ClapPluginDefinition {
    descriptor: ClapPluginDescriptor,
    definition: PluginDefinition<Clap>,
}

impl From<PluginFactoryBuilder<Clap>> for ClapPluginFactory {
    fn from(builder: PluginFactoryBuilder<Clap>) -> Self {
        ClapPluginFactory {
            vtable: CLAP_PLUGIN_FACTORY_VTABLE,
            definitions: builder
                .into_iter()
                .map(|definition| ClapPluginDefinition {
                    descriptor: definition.descriptor.clone().into(),
                    definition,
                })
                .collect(),
        }
    }
}

/// `clap_plugin_factory.get_plugin_count` callback.
///
/// # Safety
/// `factory` must be a `*const ClapPluginFactory` previously returned by this
/// module (or null, which yields `0`).
pub unsafe extern "C" fn get_plugin_count(factory: *const clap_plugin_factory) -> u32 {
    // SAFETY: per the caller contract `factory` points to a live
    // `ClapPluginFactory`; `as_ref` handles null.
    let factory = unsafe {
        match (factory as *const ClapPluginFactory).as_ref() {
            Some(f) => f,
            None => return 0,
        }
    };

    factory.definitions.len() as u32
}

/// `clap_plugin_factory.get_plugin_descriptor` callback.
///
/// # Safety
/// `factory` must be a `*const ClapPluginFactory` previously returned by this
/// module (or null, which yields null); the returned descriptor pointer stays
/// valid for the factory's lifetime.
pub unsafe extern "C" fn get_plugin_descriptor(
    factory: *const clap_plugin_factory,
    index: u32,
) -> *const clap_plugin_descriptor {
    // SAFETY: per the caller contract `factory` points to a live
    // `ClapPluginFactory`; `as_ref` handles null.
    let factory = unsafe {
        match (factory as *const ClapPluginFactory).as_ref() {
            Some(f) => f,
            None => return null(),
        }
    };

    factory
        .definitions
        .get(index as usize)
        .map_or_else(null, |d| {
            d.descriptor.get() as *const clap_plugin_descriptor
        })
}

/// `clap_plugin_factory.create_plugin` callback.
///
/// # Safety
/// `factory` must be a `*const ClapPluginFactory` previously returned by this
/// module; `plugin_id` must be null or a valid NUL-terminated C string; `host`
/// must be null or a valid `clap_host` valid for the plugin's lifetime.
pub unsafe extern "C" fn create_plugin(
    factory: *const clap_plugin_factory,
    host: *const clap_host,
    plugin_id: *const c_char,
) -> *const clap_plugin {
    if plugin_id.is_null() {
        return null();
    }

    // SAFETY: `plugin_id` is non-null and a valid NUL-terminated string per the
    // caller contract.
    let id = unsafe { CStr::from_ptr(plugin_id) };
    // SAFETY: per the caller contract `factory` points to a live
    // `ClapPluginFactory`; `as_ref` handles null.
    let factory = unsafe {
        match (factory as *const ClapPluginFactory).as_ref() {
            Some(f) => f,
            None => return null(),
        }
    };

    let Some(d) = factory
        .definitions
        .iter()
        .find(|d| d.definition.descriptor.id.as_ref() == id)
    else {
        return null();
    };

    let plugin = (d.definition.creator)();
    let wrapper = ClapPluginWrapper::new(plugin, &d.definition, host);
    let clap_plugin = clap_plugin {
        init: Some(ClapPluginExtern::init),
        activate: Some(ClapPluginExtern::activate),
        deactivate: Some(ClapPluginExtern::deactivate),
        reset: Some(ClapPluginExtern::reset),
        destroy: Some(ClapPluginExtern::destroy),
        start_processing: Some(ClapPluginExtern::start_processing),
        stop_processing: Some(ClapPluginExtern::stop_processing),
        process: Some(ClapPluginExtern::process),
        on_main_thread: Some(ClapPluginExtern::on_main_thread),
        get_extension: Some(ClapPluginExtern::get_extension),
        desc: d.descriptor.get() as *const _,
        plugin_data: Box::into_raw(Box::new(wrapper)) as *mut c_void,
    };
    Box::into_raw(Box::new(clap_plugin)) as *const clap_plugin
}
