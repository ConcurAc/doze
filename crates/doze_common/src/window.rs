//! Window types shared by the plugin and host seams.

/// Host window system a native handle belongs to.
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
/// GUIs. `handle` is an xlib window id, wayland surface pointer, HWND, or
/// NSView pointer depending on [`WindowApi`].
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
