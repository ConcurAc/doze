//! `IPlugFrame` the host installs on a plugin's view.
//!
//! VST3 only reports view resize through this interface; show/hide/close come
//! through the component handler and the host application. Forward resizes to
//! the rack's [`GuiHost`] sink.
//!
//! This is an inbound host callback, so `unsafe` is allowed here.

#![allow(unsafe_code)]

use std::sync::Arc;

use doze_host::GuiHost;
use vst3::Class;
use vst3::Steinberg::{
    IPlugFrame, IPlugFrameTrait, IPlugView, ViewRect, kResultFalse, kResultOk, tresult,
};

/// Host-side `IPlugFrame` that forwards view resize requests to [`GuiHost`].
pub(crate) struct Vst3PlugFrame {
    gui: Arc<dyn GuiHost>,
}

impl Vst3PlugFrame {
    pub(crate) fn new(gui: Arc<dyn GuiHost>) -> Self {
        Self { gui }
    }
}

impl Class for Vst3PlugFrame {
    type Interfaces = (IPlugFrame,);
}

impl IPlugFrameTrait for Vst3PlugFrame {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn resizeView(&self, _view: *mut IPlugView, new_size: *mut ViewRect) -> tresult {
        if new_size.is_null() {
            return kResultFalse;
        }
        // SAFETY: non-null, and the plugin owns the rect for the call.
        let rect = unsafe { &*new_size };
        let width = (rect.right - rect.left).max(0) as u32;
        let height = (rect.bottom - rect.top).max(0) as u32;
        if self.gui.resize(width, height) {
            kResultOk
        } else {
            kResultFalse
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use doze_host::GuiHost;
    use vst3::Steinberg::{IPlugFrameTrait, ViewRect, kResultFalse, kResultOk};

    use super::Vst3PlugFrame;

    #[derive(Default)]
    struct RecordingGui {
        resized: Mutex<Option<(u32, u32)>>,
        accept: bool,
    }

    impl GuiHost for RecordingGui {
        fn resize(&self, width: u32, height: u32) -> bool {
            *self.resized.lock().unwrap() = Some((width, height));
            self.accept
        }
        fn show(&self) -> bool {
            true
        }
        fn hide(&self) -> bool {
            true
        }
        fn closed(&self, _destroyed: bool) {}
    }

    #[test]
    fn resize_view_forwards_to_gui_host() {
        let rec = Arc::new(RecordingGui {
            accept: true,
            ..Default::default()
        });
        let frame = Vst3PlugFrame::new(rec.clone());
        let mut rect = ViewRect {
            left: 10,
            top: 20,
            right: 330,
            bottom: 220,
        };
        // SAFETY: `rect` outlives the call and the view pointer is unused.
        let result = unsafe {
            frame.resizeView(std::ptr::null_mut(), &mut rect)
        };
        assert_eq!(result, kResultOk);
        assert_eq!(*rec.resized.lock().unwrap(), Some((320, 200)));
    }

    #[test]
    fn resize_view_rejects_null_and_declined() {
        let rec = Arc::new(RecordingGui::default());
        let frame = Vst3PlugFrame::new(rec.clone());
        // SAFETY: null is explicitly rejected by the callback.
        assert_eq!(
            unsafe { frame.resizeView(std::ptr::null_mut(), std::ptr::null_mut()) },
            kResultFalse
        );
        let mut rect = ViewRect { left: 0, top: 0, right: 10, bottom: 10 };
        // SAFETY: `rect` outlives the call.
        assert_eq!(
            unsafe { frame.resizeView(std::ptr::null_mut(), &mut rect) },
            kResultFalse
        );
    }
}
