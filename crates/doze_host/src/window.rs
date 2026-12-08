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

/// A plugin window controlled by the host.
///
/// Lifecycle matches the format's GUI extension:
/// `create` → (optional `set_parent`) → `show` → … → `hide` → `destroy`.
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
}
