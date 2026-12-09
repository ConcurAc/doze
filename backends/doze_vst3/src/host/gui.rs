//! Host-side handle to a plugin's `IEditController` view (`IPlugView`).
//!
//! Safe: the view's COM dispatch and the `IPlugFrame` callback live in
//! [`super::raw`] and [`super::frame`]; this module only routes `HostGui`.
#![deny(unsafe_code)]

use std::sync::Arc;

use doze_host::{HostGui, WindowApi, WindowHandle};

use super::raw::{RawGui, RawVst3Plugin};

/// A plugin window controlled by the host.
pub struct Vst3Gui {
    inner: RawGui,
}

impl Vst3Gui {
    /// Ask the controller for a view. `None` when it exposes no GUI.
    pub(crate) fn new(raw: Arc<RawVst3Plugin>) -> Option<Self> {
        Some(Self {
            inner: raw.create_gui()?,
        })
    }
}

impl HostGui for Vst3Gui {
    fn create(&self, api: WindowApi, _is_floating: bool) -> bool {
        self.inner.create(api)
    }

    fn destroy(&self) {
        self.inner.destroy();
    }

    fn set_parent(&self, parent: Option<WindowHandle>) {
        self.inner.set_parent(parent);
    }

    fn show(&self) -> bool {
        // VST3 has no show callback: the view is visible as soon as the host
        // attaches its parent window, so there is nothing left to do here.
        true
    }

    fn hide(&self) -> bool {
        self.inner.hide()
    }

    fn set_size(&self, width: u32, height: u32) -> bool {
        self.inner.set_size(width, height)
    }

    fn get_size(&self) -> Option<(u32, u32)> {
        self.inner.get_size()
    }

    fn can_resize(&self) -> bool {
        self.inner.can_resize()
    }
}
