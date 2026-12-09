//! `IComponentHandler` the host installs on a plugin's edit controller.
//!
//! A plugin's editor reports knob moves through `performEdit`; the host writes
//! them back into the controller so its parameter state stays in sync. A
//! plugin's `restartComponent` forwards to the installed [`HostCallbacks`].
//!
//! This is an inbound host callback, so `unsafe` is allowed here.

#![allow(unsafe_code)]

use std::sync::Arc;

use doze_host::HostCallbacks;
use vst3::Steinberg::{int32, kResultOk, tresult};
use vst3::Steinberg::Vst::{
    IComponentHandler, IComponentHandlerTrait, IEditController, IEditControllerTrait, ParamID,
    ParamValue,
};
use vst3::{Class, ComPtr};

/// Host-side parameter handler for one controller.
pub(crate) struct HostComponentHandler {
    controller: ComPtr<IEditController>,
    callbacks: Option<Arc<dyn HostCallbacks>>,
}

impl HostComponentHandler {
    pub(crate) fn new(
        controller: ComPtr<IEditController>,
        callbacks: Option<Arc<dyn HostCallbacks>>,
    ) -> Self {
        Self {
            controller,
            callbacks,
        }
    }
}

impl Class for HostComponentHandler {
    type Interfaces = (IComponentHandler,);
}

impl IComponentHandlerTrait for HostComponentHandler {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn beginEdit(&self, _id: ParamID) -> tresult {
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn performEdit(&self, id: ParamID, value_normalized: ParamValue) -> tresult {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe {
            IEditControllerTrait::setParamNormalized(&self.controller, id, value_normalized);
        }
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn endEdit(&self, _id: ParamID) -> tresult {
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn restartComponent(&self, _flags: int32) -> tresult {
        if let Some(callbacks) = &self.callbacks {
            callbacks.restart();
        }
        kResultOk
    }
}

#[cfg(test)]
mod tests {
    use std::{path::Path, ptr::null_mut};

    use vst3::Steinberg::{IPluginBaseTrait, IPluginFactoryTrait, kResultOk};
    use vst3::Steinberg::Vst::{IEditController_iid, ParameterInfo};
    use vst3::ComPtr;

    use super::*;
    use crate::host::Vst3Library;

    // Artifact test: skip without DOZE_TEST_VST3.
    #[test]
    fn perform_edit_writes_controller_param() {
        let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
            return;
        };
        let lib = Vst3Library::load(Path::new(&path)).unwrap();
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

        let handler = HostComponentHandler::new(controller.clone(), None);
        let mut info: ParameterInfo = unsafe { std::mem::zeroed() };
        assert_eq!(
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            unsafe { controller.getParameterInfo(0, &mut info) },
            kResultOk
        );
        let id = info.id;
        let before = unsafe { controller.getParamNormalized(id) };
        let target = if (before - 0.5).abs() > 0.1 { 0.5 } else { 0.25 };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        assert_eq!(unsafe { handler.performEdit(id, target) }, kResultOk);
        let after = unsafe { controller.getParamNormalized(id) };
        assert!(
            (after - target).abs() < 1e-9,
            "before={before} after={after} target={target}"
        );
    }
}
