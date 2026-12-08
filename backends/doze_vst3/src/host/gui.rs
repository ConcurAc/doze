//! Host-side handle to a plugin's `IEditController` view (`IPlugView`).

use std::{ffi::c_char, ptr::null_mut, sync::Arc};

use vst3::Steinberg::{
    IPluginBaseTrait, IPluginFactoryTrait, IPlugView, IPlugViewTrait, ViewRect,
    kPlatformTypeX11EmbedWindowID, kResultOk,
};
use vst3::Steinberg::Vst::{
    IComponentHandler, IEditController, IEditControllerTrait, IEditController_iid,
};
use vst3::{ComPtr, ComWrapper};

use doze_host::{HostGui, WindowApi, WindowHandle};

use super::handler::HostComponentHandler;
use super::library::Vst3Library;

/// A plugin window controlled by the host.
///
/// Owns its `IEditController` (and the plugin instance behind it) for the
/// view's lifetime; the host releases the view before the controller drops.
pub struct Vst3Gui {
    _library: Arc<Vst3Library>,
    _controller: ComPtr<IEditController>,
    _handler: ComWrapper<HostComponentHandler>,
    view: ComPtr<IPlugView>,
}

unsafe impl Send for Vst3Gui {}

impl Vst3Gui {
    /// Create the controller and ask it for a view. `None` when the plugin
    /// exposes no GUI. Installs a [`HostComponentHandler`] so editor edits
    /// update the controller's parameter state.
    pub(crate) fn create(library: Arc<Vst3Library>) -> Option<Self> {
        let factory = library.factory();
        let mut controller_ptr = null_mut();
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let result = unsafe {
            factory.createInstance(library.controller_cid(), IEditController_iid.as_ptr(), &mut controller_ptr)
        };
        if result != kResultOk || controller_ptr.is_null() {
            return None;
        }
        let controller =
            // SAFETY: the pointer is a live COM object owned by this value.
            unsafe { ComPtr::<IEditController>::from_raw(controller_ptr as *mut IEditController)? };

        if unsafe { controller.initialize(null_mut()) } != kResultOk {
            return None;
        }

        let handler = ComWrapper::new(HostComponentHandler::new(controller.clone()));
        let handler_ptr = handler.to_com_ptr::<IComponentHandler>()?;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { controller.setComponentHandler(handler_ptr.as_ptr()) } != kResultOk {
            return None;
        }

        let view_ptr = unsafe { controller.createView(null_mut::<c_char>()) };
        let view = unsafe { ComPtr::<IPlugView>::from_raw(view_ptr)? };

        Some(Self {
            _library: library,
            _controller: controller,
            _handler: handler,
            view,
        })
    }
}

impl HostGui for Vst3Gui {
    fn create(&self, api: WindowApi, _is_floating: bool) -> bool {
        api == WindowApi::X11
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            && unsafe { self.view.isPlatformTypeSupported(kPlatformTypeX11EmbedWindowID) }
                == kResultOk
    }

    fn destroy(&self) {
        unsafe {
            self.view.removed();
        }
    }

    fn set_parent(&self, parent: Option<WindowHandle>) {
        match parent {
            Some(parent) if parent.api == WindowApi::X11 => {
                // SAFETY: pointer validity follows the VST3 contract at this call site.
                unsafe {
                    self.view
                        .attached(parent.handle as *mut _, kPlatformTypeX11EmbedWindowID);
                }
            }
            _ => unsafe {
                self.view.removed();
            },
        }
    }

    fn show(&self) -> bool {
        true
    }

    fn hide(&self) -> bool {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.view.removed() == kResultOk }
    }

    fn set_size(&self, width: u32, height: u32) -> bool {
        let mut rect = ViewRect {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.view.onSize(&mut rect) == kResultOk }
    }

    fn get_size(&self) -> Option<(u32, u32)> {
        let mut rect = ViewRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { self.view.getSize(&mut rect) } != kResultOk {
            return None;
        }
        Some((
            (rect.right - rect.left).max(0) as u32,
            (rect.bottom - rect.top).max(0) as u32,
        ))
    }
}
