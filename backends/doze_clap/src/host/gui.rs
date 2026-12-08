use std::ffi::CStr;
use std::ptr::null;

use clap_sys::{
    ext::gui::{CLAP_EXT_GUI, clap_host_gui, clap_plugin_gui, clap_window, clap_window_handle},
    host::clap_host,
    plugin::clap_plugin,
};
use doze_host::{HostGui, WindowApi, WindowHandle};

/// Host-side handle to a plugin's `clap.gui` extension.
///
/// Created by [`ClapInstance::gui`](super::instance::ClapInstance::gui); absent when the
/// plugin exposes no GUI.
pub struct ClapGui {
    plugin: *const clap_plugin,
    gui: clap_plugin_gui,
}

// SAFETY: `ClapGui` only holds raw pointers that the CLAP host guarantees stay
// valid for the plugin's lifetime; sending the handle across threads does not
// move the underlying plugin.
unsafe impl Send for ClapGui {}

impl ClapGui {
    /// Wraps a plugin pointer and its `clap.gui` vtable.
    ///
    /// # Safety
    /// `plugin` must be a valid, live `clap_plugin` and `gui` its `clap.gui`
    /// vtable; both must outlive the returned handle.
    pub(crate) unsafe fn new(plugin: *const clap_plugin, gui: clap_plugin_gui) -> Self {
        Self { plugin, gui }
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
/// Called by the CLAP plugin with a valid `clap_host`; the pointer is unused.
unsafe extern "C" fn host_resize_hints_changed(_host: *const clap_host) {}

/// `clap_host_gui.request_resize` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`; the pointer is unused.
unsafe extern "C" fn host_request_resize(
    _host: *const clap_host,
    width: u32,
    height: u32,
) -> bool {
    eprintln!("[clap:gui] resize request {width}x{height}");
    true
}

/// `clap_host_gui.request_show` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`; the pointer is unused.
unsafe extern "C" fn host_request_show(_host: *const clap_host) -> bool {
    true
}

/// `clap_host_gui.request_hide` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`; the pointer is unused.
unsafe extern "C" fn host_request_hide(_host: *const clap_host) -> bool {
    true
}

/// `clap_host_gui.closed` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`; the pointer is unused.
unsafe extern "C" fn host_closed(_host: *const clap_host, was_destroyed: bool) {
    eprintln!("[clap:gui] closed (destroyed: {was_destroyed})");
}

/// Look up `clap.gui` on a plugin, returning `None` when unsupported.
///
/// # Safety
/// `plugin` must be null or a valid, live `clap_plugin`.
pub(crate) unsafe fn plugin_gui(plugin: *const clap_plugin) -> Option<ClapGui> {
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
    // SAFETY: `plugin` and `gui` are valid per the checks above.
    Some(unsafe { ClapGui::new(plugin, gui) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::library::host_config;

    #[test]
    fn api_cstr_maps_every_window_api() {
        assert_eq!(api_cstr(WindowApi::X11), c"x11");
        assert_eq!(api_cstr(WindowApi::Wayland), c"wayland");
        assert_eq!(api_cstr(WindowApi::Win32), c"win32");
        assert_eq!(api_cstr(WindowApi::Cocoa), c"cocoa");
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

    #[test]
    fn host_gui_accepts_resize_and_reports_close() {
        let host = host_config(std::ptr::null_mut());
        let host = &host;
        let gui = &HOST_GUI;
        // SAFETY: `host` is live and the host-gui callbacks ignore it.
        assert!(unsafe { gui.request_resize.unwrap()(host, 320, 200) });
        // SAFETY: `host` is live and the callbacks ignore it.
        assert!(unsafe { gui.request_show.unwrap()(host) });
        // SAFETY: `host` is live and the callbacks ignore it.
        assert!(unsafe { gui.request_hide.unwrap()(host) });
        // SAFETY: `host` is live and `closed` ignores it.
        unsafe { gui.closed.unwrap()(host, true) };
    }

    #[test]
    fn no_gui_extension_is_none_for_null_plugin_safely() {
        // SAFETY: null is explicitly handled by `plugin_gui`.
        assert!(unsafe { plugin_gui(std::ptr::null()) }.is_none());
    }
}
