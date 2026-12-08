//! Toolkit-agnostic GUI seam.
//!
//! [`GuiBackend`] is the one trait a plugin implements per UI toolkit (slint,
//! egui, bare winit, …). The host-facing [`Gui`](super::extensions::gui::Gui)
//! extension forwards to it, so swapping toolkits never touches
//! `doze_plugin`, `doze_clap`, `doze_vst3`, or `doze_host`.
//!
//! Bind at compile time by making the plugin generic over the backend:
//! `struct MyPlugin<B: GuiBackend> { backend: B }`.

/// A callback a backend invokes when the user edits a parameter, as
/// `(param index, plain value)`. Hosts forward it to their own param system
/// (VST3 `performEdit`, for instance). Send + Sync because toolkits call it
/// from their loop thread.
pub type EditSink = Box<dyn Fn(usize, f64) + Send + Sync>;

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

/// Swappable window/rendering backend.
///
/// Lifecycle mirrors the CLAP `gui` extension:
/// `create` → (optional `set_parent`) → `show` → … → `hide` → `destroy`.
///
/// - Floating: `create(api)` then `show()`; the backend owns its window.
/// - Embedded: `create(api)` then `set_parent(Some(handle))` before `show()`;
///   the backend must render into the host's window.
///
/// Only the seven required methods carry real work; the rest default to
/// permissive no-ops so a minimal backend stays minimal.
pub trait GuiBackend: Send + Sync + 'static {
    /// Open the backend's window for the given host window API.
    fn create(&mut self, api: WindowApi) -> bool;

    /// Tear down the window. Must be idempotent.
    fn destroy(&mut self);

    /// `None` detaches to a floating window; `Some` embeds into the host's
    /// window. Backends that cannot embed (e.g. Wayland) should reject by
    /// returning a backend that reports `create`/`show` false rather than
    /// panic.
    fn set_parent(&mut self, parent: Option<WindowHandle>);

    /// Show the backend's window. Returns `false` if it cannot be shown.
    fn show(&mut self) -> bool;

    /// Hide the backend's window. Returns `false` if nothing was shown.
    fn hide(&mut self) -> bool;

    /// Current window size in logical pixels.
    fn get_size(&self) -> Option<(u32, u32)>;

    /// Request a new window size in logical pixels.
    fn set_size(&mut self, width: u32, height: u32) -> bool;

    /// Apply a UI scale factor (DPI). Default: accepted.
    fn set_scale(&mut self, _scale: f64) -> bool {
        true
    }

    /// Whether the window can be resized by the user. Default: no.
    fn can_resize(&self) -> bool {
        false
    }

    /// Resizing constraints, if any. Default: none.
    fn resize_hints(&self) -> Option<GuiResizeHints> {
        None
    }

    /// Sanitize a requested size into one the backend accepts. Default: accept.
    fn adjust_size(&mut self, size: &mut (u32, u32)) -> bool {
        let _ = size;
        true
    }

    /// Install the sink called on user parameter edits. Default: ignored.
    fn set_edit_sink(&mut self, _sink: EditSink) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records calls so tests can assert the embed seam is expressible.
    #[derive(Default)]
    struct Recorder {
        parent: Option<WindowHandle>,
        shown: bool,
    }

    impl GuiBackend for Recorder {
        fn create(&mut self, _api: WindowApi) -> bool {
            true
        }
        fn destroy(&mut self) {}
        fn set_parent(&mut self, parent: Option<WindowHandle>) {
            self.parent = parent;
        }
        fn show(&mut self) -> bool {
            self.shown = true;
            true
        }
        fn hide(&mut self) -> bool {
            self.shown = false;
            true
        }
        fn get_size(&self) -> Option<(u32, u32)> {
            Some((200, 100))
        }
        fn set_size(&mut self, _w: u32, _h: u32) -> bool {
            true
        }
    }

    #[test]
    fn embedded_parent_roundtrips_through_trait() {
        let mut backend = Recorder::default();
        let parent = WindowHandle {
            api: WindowApi::X11,
            handle: 0xdead_beef,
        };
        assert!(backend.create(WindowApi::X11));
        backend.set_parent(Some(parent));
        assert!(backend.show());
        assert_eq!(backend.parent.map(|h| h.handle), Some(0xdead_beef));
        backend.set_parent(None);
        assert!(backend.parent.is_none());
    }

    #[test]
    fn defaults_are_permissive() {
        let mut backend = Recorder::default();
        assert!(backend.set_scale(2.0));
        assert!(!backend.can_resize());
        assert!(backend.resize_hints().is_none());
        let mut size = (10, 10);
        assert!(backend.adjust_size(&mut size));
    }
}
