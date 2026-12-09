//! Host-side view of a CLAP plugin's `clap.params` extension.
//!
//! CLAP has no direct parameter setter: changes reach the plugin through the
//! audio process parameter-change queue. Until that queue exists, [`set`]
//! reports `false` and the plugin keeps its current value.
//!
//! [`set`]: doze_host::HostParams::set

use std::ffi::{CStr, c_char};
use std::sync::Arc;

use clap_sys::{
    ext::params::{
        CLAP_EXT_PARAMS, CLAP_PARAM_IS_AUTOMATABLE, CLAP_PARAM_IS_BYPASS, CLAP_PARAM_IS_HIDDEN,
        CLAP_PARAM_IS_PERIODIC, CLAP_PARAM_IS_READONLY, CLAP_PARAM_IS_STEPPED, clap_param_info,
        clap_plugin_params,
    },
    plugin::clap_plugin,
};
use doze_host::{HostParams, ParamFlags, ParamId, ParamInfo};

use super::instance::ClapPlugin;

/// `clap.params` accessor for one plugin instance.
pub struct ClapParams {
    plugin: *const clap_plugin,
    params: clap_plugin_params,
    // Keeps the plugin object (and its library) alive for this handle.
    _plugin: Arc<ClapPlugin>,
}

// SAFETY: like `ClapGui`, this only holds a raw pointer kept valid by the
// owning instance; sending it does not move the plugin.
unsafe impl Send for ClapParams {}

impl ClapParams {
    /// Wrap `inner`'s `clap.params` vtable, or `None` when absent.
    ///
    /// # Safety
    /// `inner` must own a valid, live `clap_plugin`.
    pub(crate) unsafe fn new(inner: Arc<ClapPlugin>) -> Option<Self> {
        let plugin = inner.plugin();
        let plugin_ref = unsafe { &*plugin };
        let get_extension = plugin_ref.get_extension?;
        // SAFETY: `get_extension` is the plugin callback and `plugin` is valid.
        let ext = unsafe { get_extension(plugin, CLAP_EXT_PARAMS.as_ptr()) };
        if ext.is_null() {
            return None;
        }
        // SAFETY: a non-null result points to a valid `clap_plugin_params`.
        let params = unsafe { *(ext as *const clap_plugin_params) };
        Some(Self {
            plugin,
            params,
            _plugin: inner,
        })
    }

    fn info_at(&self, index: usize) -> Option<ParamInfo> {
        let get_info = self.params.get_info?;
        let mut raw = clap_param_info {
            id: 0,
            flags: 0,
            cookie: std::ptr::null_mut(),
            name: [0; clap_sys::string_sizes::CLAP_NAME_SIZE],
            module: [0; clap_sys::string_sizes::CLAP_PATH_SIZE],
            min_value: 0.0,
            max_value: 0.0,
            default_value: 0.0,
        };
        // SAFETY: `get_info` is the plugin callback, `self.plugin` is valid, and
        // `raw` is a live out-param.
        if !unsafe { get_info(self.plugin, index as u32, &mut raw) } {
            return None;
        }
        // SAFETY: the plugin writes a NUL-terminated name into `raw.name`.
        let name = unsafe { CStr::from_ptr(raw.name.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        let flags = ParamFlags {
            automatable: raw.flags & CLAP_PARAM_IS_AUTOMATABLE != 0,
            readonly: raw.flags & CLAP_PARAM_IS_READONLY != 0,
            hidden: raw.flags & CLAP_PARAM_IS_HIDDEN != 0,
            stepped: raw.flags & CLAP_PARAM_IS_STEPPED != 0,
            periodic: raw.flags & CLAP_PARAM_IS_PERIODIC != 0,
            bypass: raw.flags & CLAP_PARAM_IS_BYPASS != 0,
        };
        Some(ParamInfo {
            id: raw.id,
            name,
            min: raw.min_value,
            max: raw.max_value,
            default: raw.default_value,
            step_count: None,
            flags,
        })
    }

    fn index_of(&self, id: ParamId) -> Option<usize> {
        (0..self.count()).find(|&index| self.info_at(index).is_some_and(|info| info.id == id))
    }
}

impl HostParams for ClapParams {
    fn count(&self) -> usize {
        match self.params.count {
            // SAFETY: `count` is the plugin callback and `self.plugin` is valid.
            Some(count) => unsafe { count(self.plugin) as usize },
            None => 0,
        }
    }

    fn info(&self, index: usize) -> Option<ParamInfo> {
        self.info_at(index)
    }

    fn get(&self, id: ParamId) -> Option<f64> {
        let info = self.info_at(self.index_of(id)?)?;
        let get_value = self.params.get_value?;
        let mut plain = 0.0;
        // SAFETY: `get_value` is the plugin callback, `self.plugin` is valid,
        // and `plain` is a live out-param.
        if !unsafe { get_value(self.plugin, id, &mut plain) } {
            return None;
        }
        Some(info.normalize(plain))
    }

    fn set(&self, _id: ParamId, _normalized: f64) -> bool {
        // CLAP applies parameter changes through the audio process queue.
        false
    }

    fn value_to_text(&self, id: ParamId, normalized: f64) -> Option<String> {
        let info = self.info_at(self.index_of(id)?)?;
        let value_to_text = self.params.value_to_text?;
        let mut buf = [0 as c_char; 256];
        // SAFETY: `value_to_text` is the plugin callback, `self.plugin` is valid,
        // and `buf` is a live out-buffer.
        let ok = unsafe {
            value_to_text(
                self.plugin,
                id,
                info.denormalize(normalized),
                buf.as_mut_ptr(),
                buf.len() as u32,
            )
        };
        if !ok {
            return None;
        }
        // SAFETY: the plugin writes a NUL-terminated string into `buf`.
        Some(unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned())
    }
}
