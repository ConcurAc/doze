//! Host-side view of a VST3 `IEditController`'s parameters.
//!
//! VST3 parameter values are already normalized to `0..=1`, so
//! [`ParamInfo::min`]/[`max`] are `0`/`1` and `set` maps straight onto
//! `setParamNormalized`.
//!
//! Safe: the controller dispatch lives in [`super::raw`].
//!
//! ponytail: `setParamNormalized` updates the controller (and its editor) but
//! not yet the component's audio process; that needs `inputParameterChanges`,
//! which arrives with the parameter-event queue. Add when audio-rate automation
//! is required.
#![deny(unsafe_code)]

use std::sync::Arc;

use doze_host::{HostParams, ParamFlags, ParamId, ParamInfo};
use vst3::Steinberg::Vst::ParameterInfo_::ParameterFlags_::{
    kCanAutomate, kIsBypass, kIsHidden, kIsReadOnly, kIsWrapAround,
};

use super::raw::RawVst3Plugin;

/// `IEditController` accessor for one plugin instance.
pub struct Vst3Params {
    raw: Arc<RawVst3Plugin>,
}

impl Vst3Params {
    pub(crate) fn new(raw: Arc<RawVst3Plugin>) -> Self {
        Self { raw }
    }

    fn index_of(&self, id: ParamId) -> Option<usize> {
        (0..self.count()).find(|&index| self.info_at(index).is_some_and(|info| info.id == id))
    }

    fn info_at(&self, index: usize) -> Option<ParamInfo> {
        let raw = self.raw.param_info(index as u32)?;
        Some(ParamInfo {
            id: raw.id,
            name: raw.name,
            min: 0.0,
            max: 1.0,
            default: raw.default,
            step_count: raw.step_count,
            flags: ParamFlags {
                automatable: raw.flags & kCanAutomate != 0,
                readonly: raw.flags & kIsReadOnly != 0,
                hidden: raw.flags & kIsHidden != 0,
                stepped: raw.step_count.is_some(),
                periodic: raw.flags & kIsWrapAround != 0,
                bypass: raw.flags & kIsBypass != 0,
            },
        })
    }
}

impl HostParams for Vst3Params {
    fn count(&self) -> usize {
        self.raw.param_count()
    }

    fn info(&self, index: usize) -> Option<ParamInfo> {
        self.info_at(index)
    }

    fn get(&self, id: ParamId) -> Option<f64> {
        self.index_of(id)?;
        Some(self.raw.param_get(id))
    }

    fn set(&self, id: ParamId, normalized: f64) -> bool {
        if self.index_of(id).is_none() {
            return false;
        }
        self.raw.param_set(id, normalized)
    }

    fn value_to_text(&self, id: ParamId, normalized: f64) -> Option<String> {
        self.index_of(id)?;
        self.raw.param_text(id, normalized)
    }
}
