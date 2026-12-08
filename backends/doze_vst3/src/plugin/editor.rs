//! VST3 controller object (`IEditController`) backed by its own plugin instance.

use std::cell::UnsafeCell;
use std::ffi::c_char;
use std::ptr;

use doze_plugin::{
    extensions::params::{Param, ParamFlags},
    factory::plugin::PluginDefinition,
    plugin::Plugin,
};
use vst3::Steinberg::Vst::{
    IComponentHandler, IEditController, IEditControllerTrait, ParamID, ParamValue, ParameterInfo,
    ParameterInfo_, String128, TChar,
};
use vst3::Steinberg::{
    FUnknown, IBStream, IPlugView, IPluginBaseTrait, int32, kInvalidArgument, kNotImplemented,
    kResultFalse, kResultOk, tresult,
};

use crate::{
    Vst3,
    plugin::{Vst3Resources, copy_wstring, wstring_to_string},
};

/// `IEditController` half of a plugin instance; owns its own plugin.
pub struct Vst3Controller {
    plugin: UnsafeCell<Box<dyn Plugin>>,
    resources: Vst3Resources,
    /// Host handler for `beginEdit`/`performEdit`/`endEdit`, set by the host.
    handler: std::cell::Cell<*mut IComponentHandler>,
}

impl Vst3Controller {
    /// Build a controller (and its plugin instance) from a definition.
    pub fn new(definition: &PluginDefinition<Vst3>) -> Self {
        let plugin = (definition.creator)();
        let resources = Vst3Resources::new(definition, plugin.as_ref());
        Self {
            plugin: UnsafeCell::new(plugin),
            resources,
            handler: std::cell::Cell::new(ptr::null_mut()),
        }
    }

    pub(crate) fn resources(&self) -> &Vst3Resources {
        &self.resources
    }

    pub(crate) fn handler(&self) -> *mut IComponentHandler {
        self.handler.get()
    }

    pub(crate) fn plugin(&self) -> &dyn Plugin {
        // SAFETY: the host serializes controller calls; no mutable borrow is live.
        unsafe { &**self.plugin.get() }
    }

    pub(crate) fn plugin_mut(&self) -> &mut dyn Plugin {
        // SAFETY: same contract as `plugin()`; the host does not call concurrently.
        unsafe { &mut **self.plugin.get() }
    }

    fn set_param(&self, id: ParamID, normalized: f64) -> tresult {
        let Some(index) = self.resources.param_index(id) else {
            return kInvalidArgument;
        };
        let Some(param) = self.resources.param(self.plugin(), index) else {
            return kInvalidArgument;
        };
        let plain = normalized_to_plain(param, normalized);
        let plugin = self.plugin_mut();
        match &self.resources.params {
            Some((_, params)) if (params.set)(plugin, index, plain) => kResultOk,
            _ => kResultFalse,
        }
    }
}

fn normalized_to_plain(param: &Param, normalized: f64) -> f64 {
    let min = param.value.get_min();
    let max = param.value.get_max();
    min + normalized.clamp(0.0, 1.0) * (max - min)
}

fn plain_to_normalized(param: &Param, plain: f64) -> f64 {
    let min = param.value.get_min();
    let max = param.value.get_max();
    let range = max - min;
    if range == 0.0 {
        0.0
    } else {
        ((plain - min) / range).clamp(0.0, 1.0)
    }
}

fn param_flags(param: &Param) -> int32 {
    let mut flags = ParameterInfo_::ParameterFlags_::kNoFlags;
    if param.flags.contains(ParamFlags::AUTOMATABLE) {
        flags |= ParameterInfo_::ParameterFlags_::kCanAutomate;
    }
    if param.flags.contains(ParamFlags::READONLY) {
        flags |= ParameterInfo_::ParameterFlags_::kIsReadOnly;
    }
    if param.flags.contains(ParamFlags::HIDDEN) {
        flags |= ParameterInfo_::ParameterFlags_::kIsHidden;
    }
    if param.flags.contains(ParamFlags::PERIODIC) {
        flags |= ParameterInfo_::ParameterFlags_::kIsWrapAround;
    }
    if param.value.is_bypass() {
        flags |= ParameterInfo_::ParameterFlags_::kIsBypass
            | ParameterInfo_::ParameterFlags_::kCanAutomate;
    }
    flags
}

impl vst3::Class for Vst3Controller {
    type Interfaces = (IEditController,);
}

impl IPluginBaseTrait for Vst3Controller {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn initialize(&self, _context: *mut FUnknown) -> tresult {
        // SAFETY: see `plugin()`; initialization precedes concurrent use.
        unsafe { (&mut **self.plugin.get()).init() };
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn terminate(&self) -> tresult {
        kResultOk
    }
}

impl IEditControllerTrait for Vst3Controller {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setComponentState(&self, _state: *mut IBStream) -> tresult {
        kNotImplemented
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setState(&self, _state: *mut IBStream) -> tresult {
        kNotImplemented
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getState(&self, _state: *mut IBStream) -> tresult {
        kNotImplemented
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getParameterCount(&self) -> int32 {
        self.resources.param_count(self.plugin()) as int32
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getParameterInfo(&self, param_index: int32, info: *mut ParameterInfo) -> tresult {
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(info) = (unsafe { info.as_mut() }) else {
            return kInvalidArgument;
        };
        let index = param_index as usize;
        let plugin = self.plugin();
        let Some(param) = self.resources.param(plugin, index) else {
            return kInvalidArgument;
        };
        let Some(id) = self.resources.param_id(plugin, index) else {
            return kInvalidArgument;
        };

        info.id = id;
        copy_wstring(&param.name, &mut info.title);
        copy_wstring(&param.name, &mut info.shortTitle);
        copy_wstring("", &mut info.units);
        info.stepCount = if param.value.is_continuous() {
            0
        } else {
            (param.value.get_max() - param.value.get_min()) as int32
        };
        info.defaultNormalizedValue = plain_to_normalized(param, param.value.get_default());
        info.unitId = 0;
        info.flags = param_flags(param);
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getParamStringByValue(
        &self,
        id: ParamID,
        value_normalized: ParamValue,
        string: *mut String128,
    ) -> tresult {
        if string.is_null() {
            return kInvalidArgument;
        }
        let Some(index) = self.resources.param_index(id) else {
            return kInvalidArgument;
        };
        let Some(param) = self.resources.param(self.plugin(), index) else {
            return kInvalidArgument;
        };

        let mut text = String::new();
        if !(param.value_to_text)(&mut text, normalized_to_plain(param, value_normalized)) {
            return kResultFalse;
        }
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        copy_wstring(&text, unsafe { &mut *string });
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getParamValueByString(
        &self,
        id: ParamID,
        string: *mut TChar,
        value_normalized: *mut ParamValue,
    ) -> tresult {
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(value_normalized) = (unsafe { value_normalized.as_mut() }) else {
            return kInvalidArgument;
        };
        let Some(index) = self.resources.param_index(id) else {
            return kInvalidArgument;
        };
        let Some(param) = self.resources.param(self.plugin(), index) else {
            return kInvalidArgument;
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let Some(text) = (unsafe { wstring_to_string(string) }) else {
            return kInvalidArgument;
        };
        let Some(plain) = (param.text_to_value)(&text) else {
            return kResultFalse;
        };
        *value_normalized = plain_to_normalized(param, plain);
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn normalizedParamToPlain(
        &self,
        id: ParamID,
        value_normalized: ParamValue,
    ) -> ParamValue {
        let Some(index) = self.resources.param_index(id) else {
            return value_normalized;
        };
        match self.resources.param(self.plugin(), index) {
            Some(param) => normalized_to_plain(param, value_normalized),
            None => value_normalized,
        }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn plainParamToNormalized(&self, id: ParamID, plain_value: ParamValue) -> ParamValue {
        let Some(index) = self.resources.param_index(id) else {
            return 0.0;
        };
        match self.resources.param(self.plugin(), index) {
            Some(param) => plain_to_normalized(param, plain_value),
            None => 0.0,
        }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getParamNormalized(&self, id: ParamID) -> ParamValue {
        let Some(index) = self.resources.param_index(id) else {
            return 0.0;
        };
        match self.resources.param(self.plugin(), index) {
            Some(param) => plain_to_normalized(param, param.value.get()),
            None => 0.0,
        }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setParamNormalized(&self, id: ParamID, value: ParamValue) -> tresult {
        self.set_param(id, value)
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setComponentHandler(&self, handler: *mut IComponentHandler) -> tresult {
        self.handler.set(handler);
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn createView(&self, _name: *const c_char) -> *mut IPlugView {
        if self.resources.gui.is_none() {
            return ptr::null_mut();
        }
        // SAFETY: the view is an owned COM object; it borrows this controller,
        // which the host keeps alive until it releases the view.
        match vst3::ComWrapper::new(crate::plugin::view::Vst3View::new(self))
            .to_com_ptr::<IPlugView>()
        {
            Some(view) => view.into_raw(),
            None => ptr::null_mut(),
        }
    }
}
