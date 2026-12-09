//! Host-side view of a CLAP plugin's `clap.gui` extension.
//!
//! This module is safe: the plugin callback dispatch and the host-side
//! `clap_host_gui` vtable both live elsewhere (in [`super::raw`] and
//! [`super::library`] respectively).
#![deny(unsafe_code)]

use std::sync::Arc;

use doze_host::{GuiResizeHints, HostGui, WindowApi, WindowHandle};

use super::raw::RawClapPlugin;

/// Host-side handle to a plugin's `clap.gui` extension.
///
/// Created by [`ClapInstance::gui`](super::instance::ClapInstance::gui); absent
/// when the plugin exposes no GUI.
pub struct ClapGui {
    raw: Arc<RawClapPlugin>,
}

impl ClapGui {
    /// Wrap a plugin's `clap.gui`, or `None` when it exposes none.
    pub(crate) fn new(raw: Arc<RawClapPlugin>) -> Option<Self> {
        raw.has_gui().then_some(Self { raw })
    }
}

impl HostGui for ClapGui {
    fn create(&self, api: WindowApi, is_floating: bool) -> bool {
        self.raw.gui_create(api, is_floating)
    }

    fn destroy(&self) {
        self.raw.gui_destroy();
    }

    fn set_parent(&self, parent: Option<WindowHandle>) {
        self.raw.gui_set_parent(parent);
    }

    fn show(&self) -> bool {
        self.raw.gui_show()
    }

    fn hide(&self) -> bool {
        self.raw.gui_hide()
    }

    fn set_size(&self, width: u32, height: u32) -> bool {
        self.raw.gui_set_size(width, height)
    }

    fn get_size(&self) -> Option<(u32, u32)> {
        self.raw.gui_get_size()
    }

    fn get_preferred_api(&self) -> Option<(WindowApi, bool)> {
        self.raw.gui_get_preferred_api()
    }

    fn can_resize(&self) -> bool {
        self.raw.gui_can_resize()
    }

    fn get_resize_hints(&self) -> Option<GuiResizeHints> {
        self.raw.gui_get_resize_hints()
    }

    fn adjust_size(&self, size: &mut (u32, u32)) -> bool {
        self.raw.gui_adjust_size(size)
    }
}
