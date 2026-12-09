//! Host-side handle to a plugin's `IEditController` view (`IPlugView`).

use std::{ffi::c_char, ptr::null_mut, sync::Arc};

use doze_host::{GuiHost, HostGui, WindowApi, WindowHandle};
use vst3::Steinberg::{
    FIDString, IPluginBaseTrait, IPluginFactoryTrait, IPlugView, IPlugViewTrait, ViewRect,
    kPlatformTypeHWND, kPlatformTypeNSView, kPlatformTypeWaylandSurfaceID,
    kPlatformTypeX11EmbedWindowID, kResultOk,
};
use vst3::Steinberg::Vst::{
    IComponentHandler, IEditController, IEditControllerTrait, IEditController_iid,
};
use vst3::{ComPtr, ComWrapper};

use super::frame::Vst3PlugFrame;
use super::handler::HostComponentHandler;
use super::library::Vst3Library;

/// The VST3 platform-type string matching a [`WindowApi`].
fn platform_type(api: WindowApi) -> FIDString {
    match api {
        WindowApi::X11 => kPlatformTypeX11EmbedWindowID,
        WindowApi::Wayland => kPlatformTypeWaylandSurfaceID,
        WindowApi::Win32 => kPlatformTypeHWND,
        WindowApi::Cocoa => kPlatformTypeNSView,
    }
}

/// A plugin window controlled by the host.
///
/// Owns its `IEditController` (and the plugin instance behind it) for the
/// view's lifetime; the host releases the view before the controller drops.
pub struct Vst3Gui {
    _library: Arc<Vst3Library>,
    _controller: ComPtr<IEditController>,
    _handler: ComWrapper<HostComponentHandler>,
    _frame: Option<ComWrapper<Vst3PlugFrame>>,
    view: ComPtr<IPlugView>,
}

unsafe impl Send for Vst3Gui {}

impl Vst3Gui {
    /// Create the controller and ask it for a view. `None` when the plugin
    /// exposes no GUI. Installs a [`HostComponentHandler`] so editor edits
    /// update the controller's parameter state, and, when `gui_host` is
    /// present, an `IPlugFrame` forwarding resize requests to it.
    pub(crate) fn create(
        library: Arc<Vst3Library>,
        gui_host: Option<Arc<dyn GuiHost>>,
    ) -> Option<Self> {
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

        let frame = match gui_host {
            Some(gui) => {
                let frame = ComWrapper::new(Vst3PlugFrame::new(gui));
                let frame_ptr = frame.to_com_ptr::<vst3::Steinberg::IPlugFrame>()?;
                // SAFETY: `view` is live and unattached; `frame` outlives the view.
                if unsafe { view.setFrame(frame_ptr.as_ptr()) } != kResultOk {
                    return None;
                }
                Some(frame)
            }
            None => None,
        };

        Some(Self {
            _library: library,
            _controller: controller,
            _handler: handler,
            _frame: frame,
            view,
        })
    }
}

impl HostGui for Vst3Gui {
    fn create(&self, api: WindowApi, _is_floating: bool) -> bool {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.view.isPlatformTypeSupported(platform_type(api)) == kResultOk }
    }

    fn destroy(&self) {
        unsafe {
            self.view.removed();
        }
    }

    fn set_parent(&self, parent: Option<WindowHandle>) {
        match parent {
            Some(parent) => {
                // SAFETY: pointer validity follows the VST3 contract at this call site.
                unsafe {
                    self.view
                        .attached(parent.handle as *mut _, platform_type(parent.api));
                }
            }
            None => unsafe {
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

    fn can_resize(&self) -> bool {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.view.canResize() == kResultOk }
    }
}
