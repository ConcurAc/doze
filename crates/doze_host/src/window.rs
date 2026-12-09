//! Host-side window seam.
//!
//! Mirrors the plugin-side GUI seam: a backend's plugin window implements
//! [`HostGui`] once, and `doze_host` never learns which native API is
//! underneath.

/// Host window system a plugin window attaches to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowApi {
    /// X11 (or XWayland): the handle is an xlib `Window`.
    X11,
    /// Wayland: the handle is a `wl_surface` pointer.
    Wayland,
    /// Win32: the handle is an `HWND`.
    Win32,
    /// macOS Cocoa: the handle is an `NSView` pointer.
    Cocoa,
}

/// A raw native window handle from the host, used for embedded (host-parented)
/// plugin GUIs.
#[derive(Clone, Copy, Debug)]
pub struct WindowHandle {
    /// The window system this handle belongs to.
    pub api: WindowApi,
    /// The raw native handle; interpret via [`api`](Self::api).
    pub handle: usize,
}

/// Optional resizing constraints reported to the host.
#[derive(Clone, Copy, Debug)]
pub struct GuiResizeHints {
    /// Whether the width may change.
    pub can_resize_horizontally: bool,
    /// Whether the height may change.
    pub can_resize_vertically: bool,
    /// Whether width and height must be scaled together.
    pub preserve_aspect_ratio: bool,
    /// Aspect-ratio width component.
    pub aspect_ratio_width: u32,
    /// Aspect-ratio height component.
    pub aspect_ratio_height: u32,
}

/// The host's reaction to a plugin's GUI requests.
///
/// Plugins call these through the format's GUI extension (CLAP
/// `clap_host_gui`, VST3 `IPlugFrame`). The host owns the real windows, so the
/// rack implements this and the backend forwards to it.
///
/// Every method runs on the plugin's GUI thread.
pub trait GuiHost: Send + Sync {
    /// The plugin asks for its window to be resized to `width` × `height`.
    /// Return whether the host will honor it.
    fn resize(&self, width: u32, height: u32) -> bool;

    /// The plugin asks to be shown. Return whether the host will show it.
    fn show(&self) -> bool;

    /// The plugin asks to be hidden. Return whether the host will hide it.
    fn hide(&self) -> bool;

    /// The plugin's window was closed by the user; `destroyed` reports whether
    /// the plugin destroyed the window itself.
    fn closed(&self, destroyed: bool);
}

/// A plugin window controlled by the host.
///
/// Lifecycle matches the format's GUI extension:
/// `create` → (optional `set_parent`) → `show` → … → `hide` → `destroy`.
///
/// Query/navigation methods default to permissive no-ops so backends that do
/// not expose the capability stay minimal.
pub trait HostGui {
    /// Open the plugin's window for `api`.
    fn create(&self, api: WindowApi, is_floating: bool) -> bool;

    /// Tear down the window. Must be idempotent.
    fn destroy(&self);

    /// `None` detaches to a floating window; `Some` embeds into the host window.
    fn set_parent(&self, parent: Option<WindowHandle>);

    /// Make the window visible. Returns whether the operation succeeded.
    fn show(&self) -> bool;

    /// Hide the window. Returns whether the operation succeeded.
    fn hide(&self) -> bool;

    /// Resize the window to `width` × `height`. Returns whether the operation succeeded.
    fn set_size(&self, width: u32, height: u32) -> bool;

    /// Current window size in logical pixels, if it can be queried.
    fn get_size(&self) -> Option<(u32, u32)>;

    /// Preferred window API and floating preference. Default: none.
    fn get_preferred_api(&self) -> Option<(WindowApi, bool)> {
        None
    }

    /// Whether the window can be resized by the user. Default: no.
    fn can_resize(&self) -> bool {
        false
    }

    /// Resizing constraints, if any. Default: none.
    fn get_resize_hints(&self) -> Option<GuiResizeHints> {
        None
    }

    /// Sanitize a requested size into one the plugin accepts. Default: accept.
    fn adjust_size(&self, _size: &mut (u32, u32)) -> bool {
        true
    }

    /// Set the window title. Default: ignored.
    fn set_title(&self, _title: &str) {}

    /// Set a transient (temporary) parent window. Default: ignored.
    fn set_transient(&self, _transient: Option<WindowHandle>) {}
}
