//! Host-side handle to a plugin's `IEditController` view (`IPlugView`).

use std::{ffi::c_char, ptr::null_mut, sync::Arc};

use doze_host::{GuiHost, HostGui, WindowApi, WindowHandle};
use vst3::Steinberg::{
    FIDString, IPlugView, IPlugViewTrait, ViewRect, kPlatformTypeHWND, kPlatformTypeNSView,
    kPlatformTypeWaylandSurfaceID, kPlatformTypeX11EmbedWindowID, kResultOk,
};
use vst3::Steinberg::Vst::{IEditController, IEditControllerTrait};
use vst3::{ComPtr, ComWrapper};

use super::frame::Vst3PlugFrame;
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
/// Borrows the instance's `IEditController`; the instance keeps it alive for
/// at least as long as the view, so the host releases the view first.
pub struct Vst3Gui {
    view: ComPtr<IPlugView>,
    _library: Arc<Vst3Library>,
    _controller: ComPtr<IEditController>,
    _frame: Option<ComWrapper<Vst3PlugFrame>>,
}

// SAFETY: the view is released before the controller and frame it may query,
// because `view` is declared first and Rust drops fields in declaration order.
unsafe impl Send for Vst3Gui {}

impl Vst3Gui {
    /// Ask `controller` for a view. `None` when it exposes no GUI. When
    /// `gui_host` is present, installs an `IPlugFrame` forwarding resize
    /// requests to it.
    pub(crate) fn create(
        library: Arc<Vst3Library>,
        controller: ComPtr<IEditController>,
        gui_host: Option<Arc<dyn GuiHost>>,
    ) -> Option<Self> {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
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
