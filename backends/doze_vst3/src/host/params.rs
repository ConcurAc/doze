//! Host-side view of a VST3 `IEditController`'s parameters.
//!
//! VST3 parameter values are already normalized to `0..=1`, so
//! [`ParamInfo::min`]/[`max`] are `0`/`1` and `set` maps straight onto
//! `setParamNormalized`.
//!
//! ponytail: `setParamNormalized` updates the controller (and its editor) but
//! not yet the component's audio process; that needs `inputParameterChanges`,
//! which arrives with the parameter-event queue. Add when audio-rate automation
//! is required.

use doze_host::{HostParams, ParamFlags, ParamId, ParamInfo};
use vst3::ComPtr;
use vst3::Steinberg::Vst::{
    IEditController, IEditControllerTrait, ParameterInfo,
    ParameterInfo_::ParameterFlags_::{kCanAutomate, kIsBypass, kIsHidden, kIsReadOnly, kIsWrapAround},
};
use vst3::Steinberg::kResultOk;

/// `IEditController` accessor for one plugin instance.
pub struct Vst3Params {
    controller: ComPtr<IEditController>,
}

impl Vst3Params {
    pub(crate) fn new(controller: ComPtr<IEditController>) -> Self {
        Self { controller }
    }

    fn index_of(&self, id: ParamId) -> Option<usize> {
        (0..self.count()).find(|&index| self.info_at(index).is_some_and(|info| info.id == id))
    }

    fn info_at(&self, index: usize) -> Option<ParamInfo> {
        // SAFETY: `ParameterInfo` is plain data; zero is a valid initial value.
        let mut raw: ParameterInfo = unsafe { std::mem::zeroed() };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { self.controller.getParameterInfo(index as i32, &mut raw) } != kResultOk {
            return None;
        }
        Some(ParamInfo {
            id: raw.id,
            name: utf16_string(&raw.title),
            min: 0.0,
            max: 1.0,
            default: raw.defaultNormalizedValue,
            step_count: (raw.stepCount > 0).then_some(raw.stepCount as u32),
            flags: ParamFlags {
                automatable: raw.flags & kCanAutomate != 0,
                readonly: raw.flags & kIsReadOnly != 0,
                hidden: raw.flags & kIsHidden != 0,
                stepped: raw.stepCount > 0,
                periodic: raw.flags & kIsWrapAround != 0,
                bypass: raw.flags & kIsBypass != 0,
            },
        })
    }
}

impl HostParams for Vst3Params {
    fn count(&self) -> usize {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.controller.getParameterCount() }.max(0) as usize
    }

    fn info(&self, index: usize) -> Option<ParamInfo> {
        self.info_at(index)
    }

    fn get(&self, id: ParamId) -> Option<f64> {
        self.index_of(id)?;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        Some(unsafe { self.controller.getParamNormalized(id) })
    }

    fn set(&self, id: ParamId, normalized: f64) -> bool {
        if self.index_of(id).is_none() {
            return false;
        }
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        (unsafe { self.controller.setParamNormalized(id, normalized.clamp(0.0, 1.0)) }) == kResultOk
    }

    fn value_to_text(&self, id: ParamId, normalized: f64) -> Option<String> {
        self.index_of(id)?;
        let mut buf = [0u16; 128];
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe {
            self.controller
                .getParamStringByValue(id, normalized.clamp(0.0, 1.0), &mut buf)
        } != kResultOk
        {
            return None;
        }
        Some(utf16_string(&buf))
    }
}

/// Read a NUL-terminated UTF-16 buffer.
fn utf16_string(buf: &[u16; 128]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;

    use vst3::Steinberg::Vst::{IEditController, IEditController_iid};
    use vst3::Steinberg::{IPluginBaseTrait, IPluginFactoryTrait, kResultOk};
    use vst3::ComPtr;

    use super::{HostParams, Vst3Params, utf16_string};
    use crate::host::Vst3Library;

    #[test]
    fn utf16_string_stops_at_nul() {
        let mut buf = [0u16; 128];
        buf[0] = 'A' as u16;
        buf[1] = 'B' as u16;
        assert_eq!(utf16_string(&buf), "AB");
    }

    // Artifact test: skip without DOZE_TEST_VST3.
    #[test]
    fn params_round_trip_controller() {
        let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
            return;
        };
        let lib = Vst3Library::load(std::path::Path::new(&path)).unwrap();
        let mut ptr = null_mut();
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let result = unsafe {
            lib.factory()
                .createInstance(lib.controller_cid(), IEditController_iid.as_ptr(), &mut ptr)
        };
        assert_eq!(result, kResultOk);
        let controller =
            // SAFETY: the pointer is a live COM object owned by this value.
            unsafe { ComPtr::<IEditController>::from_raw(ptr as *mut IEditController) }.unwrap();
        assert_eq!(unsafe { controller.initialize(null_mut()) }, kResultOk);

        let params = Vst3Params::new(controller);
        let count = params.count();
        if count == 0 {
            return;
        }
        let info = params.info(0).unwrap();
        assert!(params.get(info.id).is_some());
        assert!(params.set(info.id, 0.5));
        assert!((params.get(info.id).unwrap() - 0.5).abs() < 1e-6);
        assert!(params.value_to_text(info.id, 0.5).is_some());
        assert!(!params.set(u32::MAX, 0.5));
    }
}
