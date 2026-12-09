use std::ffi::CStr;
use std::ptr::null;
use std::sync::Arc;

use clap_sys::{
    ext::gui::{CLAP_EXT_GUI, clap_gui_resize_hints, clap_host_gui, clap_plugin_gui, clap_window, clap_window_handle},
    host::clap_host,
    plugin::clap_plugin,
};
use doze_host::{GuiResizeHints, HostGui, WindowApi, WindowHandle};

use super::instance::ClapPlugin;

/// Host-side handle to a plugin's `clap.gui` extension.
///
/// Created by [`ClapInstance::gui`](super::instance::ClapInstance::gui); absent when the
/// plugin exposes no GUI.
pub struct ClapGui {
    plugin: *const clap_plugin,
    gui: clap_plugin_gui,
    // Keeps the plugin object (and its library) alive for this handle.
    _plugin: Arc<ClapPlugin>,
}

// SAFETY: `ClapGui` only holds raw pointers that the CLAP host guarantees stay
// valid for the plugin's lifetime; sending the handle across threads does not
// move the underlying plugin.
unsafe impl Send for ClapGui {}

impl ClapGui {
    /// Wraps a plugin object and its `clap.gui` vtable.
    ///
    /// # Safety
    /// `inner` must own a live `clap_plugin` whose `clap.gui` vtable is `gui`.
    pub(crate) unsafe fn new(inner: Arc<ClapPlugin>, gui: clap_plugin_gui) -> Self {
        let plugin = inner.plugin();
        Self {
            plugin,
            gui,
            _plugin: inner,
        }
    }

    /// Shows the plugin editor.
    pub fn show(&self) -> bool {
        // SAFETY: `show` is present (checked at construction) and `plugin` is
        // valid per the `new` contract.
        unsafe { self.gui.show.unwrap()(self.plugin) }
    }

    /// Hides the plugin editor.
    pub fn hide(&self) -> bool {
        // SAFETY: `hide` is present (checked at construction) and `plugin` is
        // valid per the `new` contract.
        unsafe { self.gui.hide.unwrap()(self.plugin) }
    }

    /// Requests an editor size in logical pixels.
    pub fn set_size(&self, width: u32, height: u32) -> bool {
        match self.gui.set_size {
            // SAFETY: `set_size` is present and `plugin` is valid per `new`.
            Some(set_size) => unsafe { set_size(self.plugin, width, height) },
            None => false,
        }
    }

    /// Reads the editor size in logical pixels.
    pub fn get_size(&self) -> Option<(u32, u32)> {
        let get_size = self.gui.get_size?;
        let (mut width, mut height) = (0, 0);
        // SAFETY: `get_size` is present and `plugin` is valid per `new`; the
        // out-params point at live locals.
        unsafe { get_size(self.plugin, &mut width, &mut height) }.then_some((width, height))
    }
}

fn api_cstr(api: WindowApi) -> &'static CStr {
    match api {
        WindowApi::X11 => c"x11",
        WindowApi::Wayland => c"wayland",
        WindowApi::Win32 => c"win32",
        WindowApi::Cocoa => c"cocoa",
    }
}

fn api_from_cstr(api: &CStr) -> Option<WindowApi> {
    if api == c"x11" {
        Some(WindowApi::X11)
    } else if api == c"wayland" {
        Some(WindowApi::Wayland)
    } else if api == c"win32" {
        Some(WindowApi::Win32)
    } else if api == c"cocoa" {
        Some(WindowApi::Cocoa)
    } else {
        None
    }
}

impl HostGui for ClapGui {
    fn create(&self, api: WindowApi, is_floating: bool) -> bool {
        // SAFETY: `create` is present (checked at construction) and `plugin` is
        // valid per `new`; `api` is a static C string.
        unsafe { self.gui.create.unwrap()(self.plugin, api_cstr(api).as_ptr(), is_floating) }
    }

    fn destroy(&self) {
        // SAFETY: `destroy` is present per the `clap.gui` contract and `plugin`
        // is valid per `new`.
        unsafe { self.gui.destroy.unwrap()(self.plugin) }
    }

    fn set_parent(&self, parent: Option<WindowHandle>) {
        let Some(set_parent) = self.gui.set_parent else {
            return;
        };
        let Some(parent) = parent else {
            // SAFETY: `set_parent` is present and `plugin` is valid per `new`;
            // null detaches to a floating window.
            unsafe { set_parent(self.plugin, null()) };
            return;
        };
        let window = clap_window {
            api: api_cstr(parent.api).as_ptr(),
            specific: clap_window_handle {
                ptr: parent.handle as *mut _,
            },
        };
        // SAFETY: `set_parent` is present, `plugin` is valid per `new`, and
        // `window` is a live local that describes the host window.
        unsafe { set_parent(self.plugin, &window) };
    }

    fn show(&self) -> bool {
        ClapGui::show(self)
    }

    fn hide(&self) -> bool {
        ClapGui::hide(self)
    }

    fn set_size(&self, width: u32, height: u32) -> bool {
        ClapGui::set_size(self, width, height)
    }

    fn get_size(&self) -> Option<(u32, u32)> {
        ClapGui::get_size(self)
    }

    fn get_preferred_api(&self) -> Option<(WindowApi, bool)> {
        let get_preferred_api = self.gui.get_preferred_api?;
        // SAFETY: the plugin may only query for the plugin object handed to it.
        let mut api = null();
        let mut floating = false;
        if !unsafe { get_preferred_api(self.plugin, &mut api, &mut floating) } {
            return None;
        }
        if api.is_null() {
            return None;
        }
        // SAFETY: the plugin wrote a valid NUL-terminated string into `api`.
        let api = api_from_cstr(unsafe { CStr::from_ptr(api) })?;
        Some((api, floating))
    }

    fn can_resize(&self) -> bool {
        let Some(can_resize) = self.gui.can_resize else {
            return false;
        };
        // SAFETY: the plugin may only query for the plugin object handed to it.
        unsafe { can_resize(self.plugin) }
    }

    fn get_resize_hints(&self) -> Option<GuiResizeHints> {
        let get_resize_hints = self.gui.get_resize_hints?;
        let mut hints = clap_gui_resize_hints {
            can_resize_horizontally: false,
            can_resize_vertically: false,
            preserve_aspect_ratio: false,
            aspect_ratio_width: 0,
            aspect_ratio_height: 0,
        };
        // SAFETY: the plugin may only query for the plugin object handed to it.
        if !unsafe { get_resize_hints(self.plugin, &mut hints) } {
            return None;
        }
        Some(GuiResizeHints {
            can_resize_horizontally: hints.can_resize_horizontally,
            can_resize_vertically: hints.can_resize_vertically,
            preserve_aspect_ratio: hints.preserve_aspect_ratio,
            aspect_ratio_width: hints.aspect_ratio_width,
            aspect_ratio_height: hints.aspect_ratio_height,
        })
    }

    fn adjust_size(&self, size: &mut (u32, u32)) -> bool {
        let Some(adjust_size) = self.gui.adjust_size else {
            return true;
        };
        // SAFETY: the plugin may only query for the plugin object handed to it.
        unsafe { adjust_size(self.plugin, &mut size.0, &mut size.1) }
    }
}

/// Host-side `clap.gui` vtable the plugin calls back into.
pub(crate) static HOST_GUI: clap_host_gui = clap_host_gui {
    resize_hints_changed: Some(host_resize_hints_changed),
    request_resize: Some(host_request_resize),
    request_show: Some(host_request_show),
    request_hide: Some(host_request_hide),
    closed: Some(host_closed),
};

/// `clap_host_gui.resize_hints_changed` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_resize_hints_changed(_host: *const clap_host) {}

/// `clap_host_gui.request_resize` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_request_resize(host: *const clap_host, width: u32, height: u32) -> bool {
    // SAFETY: `host` is valid per the callback contract.
    unsafe { super::library::host_data(host) }
        .and_then(super::library::HostData::gui_host)
        .is_some_and(|gui| gui.resize(width, height))
}

/// `clap_host_gui.request_show` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_request_show(host: *const clap_host) -> bool {
    // SAFETY: `host` is valid per the callback contract.
    unsafe { super::library::host_data(host) }
        .and_then(super::library::HostData::gui_host)
        .is_some_and(|gui| gui.show())
}

/// `clap_host_gui.request_hide` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_request_hide(host: *const clap_host) -> bool {
    // SAFETY: `host` is valid per the callback contract.
    unsafe { super::library::host_data(host) }
        .and_then(super::library::HostData::gui_host)
        .is_some_and(|gui| gui.hide())
}

/// `clap_host_gui.closed` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_closed(host: *const clap_host, was_destroyed: bool) {
    // SAFETY: `host` is valid per the callback contract.
    if let Some(gui) = unsafe { super::library::host_data(host) }
        .and_then(super::library::HostData::gui_host)
    {
        gui.closed(was_destroyed);
    }
}

/// Look up `clap.gui` on a plugin, returning `None` when unsupported.
///
/// # Safety
/// `inner` must own a valid, live `clap_plugin`.
pub(crate) unsafe fn plugin_gui(inner: Arc<ClapPlugin>) -> Option<ClapGui> {
    let plugin = inner.plugin();
    if plugin.is_null() {
        return None;
    }
    // SAFETY: `plugin` is non-null and valid per the caller contract.
    let get_extension = unsafe { (*plugin).get_extension? };
    // SAFETY: `get_extension` is a valid plugin callback; `CLAP_EXT_GUI` is a
    // static NUL-terminated string.
    let ext = unsafe { get_extension(plugin, CLAP_EXT_GUI.as_ptr()) };
    if ext.is_null() {
        return None;
    }
    // SAFETY: a non-null result from `get_extension(CLAP_EXT_GUI)` points to a
    // valid `clap_plugin_gui` vtable.
    let gui = unsafe { *(ext as *const clap_plugin_gui) };
    // SAFETY: `inner` and `gui` are valid per the checks above.
    Some(unsafe { ClapGui::new(inner, gui) })
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use doze_host::GuiHost;

    use super::super::library::{HostData, host_config};
    use super::*;

    #[test]
    fn api_cstr_maps_every_window_api() {
        assert_eq!(api_cstr(WindowApi::X11), c"x11");
        assert_eq!(api_cstr(WindowApi::Wayland), c"wayland");
        assert_eq!(api_cstr(WindowApi::Win32), c"win32");
        assert_eq!(api_cstr(WindowApi::Cocoa), c"cocoa");
        assert_eq!(api_from_cstr(c"x11"), Some(WindowApi::X11));
        assert_eq!(api_from_cstr(c"wayland"), Some(WindowApi::Wayland));
        assert_eq!(api_from_cstr(c"win32"), Some(WindowApi::Win32));
        assert_eq!(api_from_cstr(c"cocoa"), Some(WindowApi::Cocoa));
        assert_eq!(api_from_cstr(c"unknown"), None);
    }

    #[test]
    fn host_exposes_gui_extension() {
        let host = host_config(std::ptr::null_mut());
        let host = &host;
        // SAFETY: `host` is a live host struct and `CLAP_EXT_GUI` is static.
        let got = unsafe { host.get_extension.unwrap()(host, CLAP_EXT_GUI.as_ptr()) };
        assert!(!got.is_null());
        assert_eq!(
            got,
            &HOST_GUI as *const clap_host_gui as *const _
        );
    }

    #[derive(Default)]
    struct RecordingGui {
        resized: Mutex<Option<(u32, u32)>>,
        closed: Mutex<Option<bool>>,
    }

    impl GuiHost for RecordingGui {
        fn resize(&self, width: u32, height: u32) -> bool {
            *self.resized.lock().unwrap() = Some((width, height));
            true
        }
        fn show(&self) -> bool {
            true
        }
        fn hide(&self) -> bool {
            true
        }
        fn closed(&self, destroyed: bool) {
            *self.closed.lock().unwrap() = Some(destroyed);
        }
    }

    #[test]
    fn host_gui_dispatches_to_installed_sink() {
        let data = HostData::new();
        let rec = Arc::new(RecordingGui::default());
        data.set_gui_host(rec.clone());
        let host = host_config(&data as *const HostData as *mut _);
        let host = &host;
        let gui = &HOST_GUI;
        // SAFETY: `host` points at the live `HostData` above.
        assert!(unsafe { gui.request_resize.unwrap()(host, 320, 200) });
        assert_eq!(*rec.resized.lock().unwrap(), Some((320, 200)));
        // SAFETY: as above.
        assert!(unsafe { gui.request_show.unwrap()(host) });
        // SAFETY: as above.
        assert!(unsafe { gui.request_hide.unwrap()(host) });
        // SAFETY: as above.
        unsafe { gui.closed.unwrap()(host, true) };
        assert_eq!(*rec.closed.lock().unwrap(), Some(true));
    }

    #[test]
    fn host_gui_without_sink_declines_requests() {
        let data = HostData::new();
        let host = host_config(&data as *const HostData as *mut _);
        let host = &host;
        let gui = &HOST_GUI;
        // SAFETY: `host` points at the live `HostData` above.
        assert!(!unsafe { gui.request_resize.unwrap()(host, 320, 200) });
        // SAFETY: as above.
        assert!(!unsafe { gui.request_show.unwrap()(host) });
        // SAFETY: as above.
        assert!(!unsafe { gui.request_hide.unwrap()(host) });
        // SAFETY: as above; `closed` is a no-op without a sink.
        unsafe { gui.closed.unwrap()(host, false) };
    }
}
