//! `IPlugView` handed to the host for the plugin's own GUI.
//!
//! The view is a thin COM shim: it forwards attach/geometry to the plugin's
//! [`Gui`](doze_plugin::extensions::gui::Gui) callbacks and reports user edits
//! through the controller's `IComponentHandler`.

use std::ffi::{CStr, c_void};

use doze_plugin::{
    extensions::Extension,
    gui::{EditSink, WindowApi, WindowHandle},
    plugin::Plugin,
};
use vst3::Steinberg::Vst::{IComponentHandler, IComponentHandlerTrait};
use vst3::Steinberg::{
    FIDString, IPlugFrame, IPlugView, IPlugViewTrait, ViewRect, kPlatformTypeX11EmbedWindowID,
    kResultFalse, kResultOk, tresult,
};
use vst3::Class;

use super::Vst3Controller;
use crate::extensions::Vst3Gui;

/// Borrows its controller. The host releases the view before terminating the
/// controller, so the pointer stays valid for the view's life.
pub struct Vst3View {
    controller: *const Vst3Controller,
}

impl Vst3View {
    /// Build a view that borrows `controller`.
    pub fn new(controller: &Vst3Controller) -> Self {
        Self {
            controller: controller as *const _,
        }
    }

    fn controller(&self) -> &Vst3Controller {
        // SAFETY: see the type comment.
        unsafe { &*self.controller }
    }

    fn gui(&self) -> Option<(std::sync::Arc<dyn Extension>, Vst3Gui)> {
        self.controller().resources().gui.clone()
    }

    fn x11(type_: FIDString) -> bool {
        !type_.is_null()
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            && unsafe { CStr::from_ptr(type_) } == unsafe { CStr::from_ptr(kPlatformTypeX11EmbedWindowID) }
    }

    fn plugin(&self) -> &mut dyn Plugin {
        self.controller().plugin_mut()
    }
}

impl Class for Vst3View {
    type Interfaces = (IPlugView,);
}

impl IPlugViewTrait for Vst3View {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn isPlatformTypeSupported(&self, type_: FIDString) -> tresult {
        if Self::x11(type_) { kResultOk } else { kResultFalse }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn attached(&self, parent: *mut c_void, type_: FIDString) -> tresult {
        if !Self::x11(type_) {
            return kResultFalse;
        }
        let Some((ext, gui)) = self.gui() else {
            return kResultFalse;
        };
        let bounds = self.controller().resources().param_bounds.clone();
        let handler = self.controller().handler() as usize;
        let plugin = self.plugin();
        if !(gui.create)(ext.as_ref(), plugin, WindowApi::X11, false) {
            return kResultFalse;
        }
        (gui.set_parent)(
            ext.as_ref(),
            plugin,
            Some(WindowHandle {
                api: WindowApi::X11,
                handle: parent as usize,
            }),
        );
        if !(gui.show)(ext.as_ref(), plugin) {
            (gui.destroy)(ext.as_ref(), plugin);
            return kResultFalse;
        }
        let sink: EditSink = Box::new(move |index, plain| {
            let Some(&(id, min, max)) = bounds.get(index) else {
                return;
            };
            let handler = handler as *mut IComponentHandler;
            // SAFETY: the pointer is a live COM object owned by this value.
            let Some(handler) = (unsafe { vst3::ComRef::from_raw(handler) }) else {
                return;
            };
            let span = max - min;
            let normalized = if span > 0.0 {
                ((plain - min) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            // SAFETY: the host set the handler on the controller and outlives
            // it. Host handlers serialize edits; toolkits may call from their
            // own loop thread.
            unsafe {
                handler.beginEdit(id);
                handler.performEdit(id, normalized);
                handler.endEdit(id);
            }
        });
        (gui.set_edit_sink)(ext.as_ref(), plugin, sink);
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn removed(&self) -> tresult {
        let Some((ext, gui)) = self.gui() else {
            return kResultOk;
        };
        (gui.destroy)(ext.as_ref(), self.plugin());
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn onWheel(&self, _distance: f32) -> tresult {
        kResultFalse
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn onKeyDown(&self, _key: u16, _key_code: i16, _modifiers: i16) -> tresult {
        kResultFalse
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn onKeyUp(&self, _key: u16, _key_code: i16, _modifiers: i16) -> tresult {
        kResultFalse
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getSize(&self, size: *mut ViewRect) -> tresult {
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(size) = (unsafe { size.as_mut() }) else {
            return kResultFalse;
        };
        let Some((ext, gui)) = self.gui() else {
            return kResultFalse;
        };
        let (width, height) = (gui.get_size)(ext.as_ref(), self.controller().plugin())
            .unwrap_or((320, 240));
        size.left = 0;
        size.top = 0;
        size.right = width as i32;
        size.bottom = height as i32;
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn onSize(&self, new_size: *mut ViewRect) -> tresult {
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(size) = (unsafe { new_size.as_ref() }) else {
            return kResultFalse;
        };
        let Some((ext, gui)) = self.gui() else {
            return kResultFalse;
        };
        let width = (size.right - size.left).max(0) as u32;
        let height = (size.bottom - size.top).max(0) as u32;
        if (gui.set_size)(ext.as_ref(), self.plugin(), width, height) {
            kResultOk
        } else {
            kResultFalse
        }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn onFocus(&self, _state: u8) -> tresult {
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setFrame(&self, _frame: *mut IPlugFrame) -> tresult {
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn canResize(&self) -> tresult {
        let Some((ext, gui)) = self.gui() else {
            return kResultFalse;
        };
        if (gui.can_resize)(ext.as_ref(), self.controller().plugin()) {
            kResultOk
        } else {
            kResultFalse
        }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn checkSizeConstraint(&self, _rect: *mut ViewRect) -> tresult {
        kResultOk
    }
}
