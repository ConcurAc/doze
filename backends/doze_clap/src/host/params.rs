//! Host-side view of a CLAP plugin's `clap.params` extension.
//!
//! CLAP has no direct parameter setter: [`set`] enqueues a param-value event
//! that the plugin applies during the next audio process block, so the change
//! lands on the audio thread. This module is safe: all plugin callback
//! dispatch happens in [`super::raw`].
//!
//! [`set`]: doze_host::HostParams::set
#![deny(unsafe_code)]

use std::sync::Arc;

use clap_sys::ext::params::{
    CLAP_PARAM_IS_AUTOMATABLE, CLAP_PARAM_IS_BYPASS, CLAP_PARAM_IS_HIDDEN, CLAP_PARAM_IS_PERIODIC,
    CLAP_PARAM_IS_READONLY, CLAP_PARAM_IS_STEPPED,
};
use doze_host::{HostParams, ParamFlags, ParamId, ParamInfo};

use super::raw::RawClapPlugin;

/// `clap.params` accessor for one plugin instance.
pub struct ClapParams {
    raw: Arc<RawClapPlugin>,
}

impl ClapParams {
    /// Wrap a plugin's `clap.params`, or `None` when it exposes none.
    pub(crate) fn new(raw: Arc<RawClapPlugin>) -> Option<Self> {
        (raw.param_count() > 0).then_some(Self { raw })
    }

    fn info_at(&self, index: usize) -> Option<ParamInfo> {
        let raw = self.raw.param_info(index as u32)?;
        Some(ParamInfo {
            id: raw.id,
            name: raw.name,
            min: raw.min,
            max: raw.max,
            default: raw.default,
            step_count: None,
            flags: ParamFlags {
                automatable: raw.flags & CLAP_PARAM_IS_AUTOMATABLE != 0,
                readonly: raw.flags & CLAP_PARAM_IS_READONLY != 0,
                hidden: raw.flags & CLAP_PARAM_IS_HIDDEN != 0,
                stepped: raw.flags & CLAP_PARAM_IS_STEPPED != 0,
                periodic: raw.flags & CLAP_PARAM_IS_PERIODIC != 0,
                bypass: raw.flags & CLAP_PARAM_IS_BYPASS != 0,
            },
        })
    }

    fn index_of(&self, id: ParamId) -> Option<usize> {
        (0..self.count()).find(|&index| self.info_at(index).is_some_and(|info| info.id == id))
    }
}

impl HostParams for ClapParams {
    fn count(&self) -> usize {
        self.raw.param_count()
    }

    fn info(&self, index: usize) -> Option<ParamInfo> {
        self.info_at(index)
    }

    fn get(&self, id: ParamId) -> Option<f64> {
        let info = self.info_at(self.index_of(id)?)?;
        let mut plain = 0.0;
        self.raw.param_value(id, &mut plain).then_some(info.normalize(plain))
    }

    fn set(&self, id: ParamId, normalized: f64) -> bool {
        // CLAP applies changes through the audio process param-event queue.
        let Some(index) = self.index_of(id) else {
            return false;
        };
        let Some(info) = self.info_at(index) else {
            return false;
        };
        self.raw.queue_param(id, info.denormalize(normalized))
    }

    fn value_to_text(&self, id: ParamId, normalized: f64) -> Option<String> {
        let info = self.info_at(self.index_of(id)?)?;
        self.raw.param_text(id, info.denormalize(normalized))
    }
}
