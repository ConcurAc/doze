use crate::{
    extensions::{Extension, PluginAccess},
    gui::{EditSink, GuiResizeHints, WindowApi, WindowHandle},
    plugin::Plugin,
};

/// Host-facing GUI contract (`clap.gui`, VST3 `IPlugView`).
///
/// Format-neutral: CLAP delegates directly, VST3 maps onto `IPlugView`. The
/// plugin implements this once by forwarding each callback to its
/// [`GuiBackend`](crate::gui::GuiBackend), so the UI toolkit is a compile-time
/// choice behind `P`:
///
/// ```ignore
/// fn bind<B: GuiBackend>() -> Gui<HostPlugin<B>> {
///     Gui {
///         is_api_supported: |_, _, _| true,
///         get_preferred_api: |_| None,
///         create: |p, api, _| p.backend.create(api),
///         destroy: |p| p.backend.destroy(),
///         set_scale: |p, s| p.backend.set_scale(s),
///         get_size: |p| p.backend.get_size(),
///         can_resize: |p| p.backend.can_resize(),
///         get_resize_hints: |p| p.backend.resize_hints(),
///         adjust_size: |p, size| p.backend.adjust_size(size),
///         set_size: |p, w, h| p.backend.set_size(w, h),
///         set_parent: |p, parent| p.backend.set_parent(parent),
///         show: |p| p.backend.show(),
///         hide: |p| p.backend.hide(),
///     }
/// }
/// ```
pub struct Gui<P: Plugin> {
    /// Whether the host supports `api` for this plugin (optionally floating).
    pub is_api_supported: fn(&P, WindowApi, bool) -> bool,
    /// `(preferred api, is_floating)`; `None` means no preference.
    pub get_preferred_api: fn(&P) -> Option<(WindowApi, bool)>,
    /// Create the editor with the host-selected `api`. `true` if it can float.
    pub create: fn(&mut P, WindowApi, bool) -> bool,
    /// Destroy the editor and release its window.
    pub destroy: fn(&mut P),
    /// Set the UI scale factor.
    pub set_scale: fn(&mut P, f64) -> bool,
    /// Current editor size in logical pixels.
    pub get_size: fn(&P) -> Option<(u32, u32)>,
    /// Whether the editor supports user resizing.
    pub can_resize: fn(&P) -> bool,
    /// Resize hints (min/max, aspect ratio), if any.
    pub get_resize_hints: fn(&P) -> Option<GuiResizeHints>,
    /// Host proposes a new size; plugin may adjust it in place.
    pub adjust_size: fn(&mut P, &mut (u32, u32)) -> bool,
    /// Apply an explicit size.
    pub set_size: fn(&mut P, u32, u32) -> bool,
    /// `None` detaches to floating; `Some` embeds into a host window.
    pub set_parent: fn(&mut P, Option<WindowHandle>),
    /// Show the editor.
    pub show: fn(&mut P) -> bool,
    /// Hide the editor.
    pub hide: fn(&mut P) -> bool,
    /// Forward user edits to the host (`(index, plain value)`).
    pub set_edit_sink: fn(&mut P, EditSink),
}

impl<P: Plugin> Extension for Gui<P> {}
impl<P: Plugin> PluginAccess<P> for Gui<P> {}

#[cfg(test)]
mod tests {
    use crate::{
        extensions::Extension,
        gui::{GuiBackend, WindowApi, WindowHandle},
        plugin::Plugin,
        process::{Process, Status},
    };

    use super::Gui;

    /// A plugin generic over its backend — the compile-time binding point.
    struct HostPlugin<B: GuiBackend> {
        backend: B,
    }

    impl<B: GuiBackend> Plugin for HostPlugin<B> {
        fn activate(&mut self, _: f64, _: u32, _: u32) -> bool {
            true
        }
        fn start_processing(&mut self) -> bool {
            true
        }
        fn process(&mut self, _: Process) -> Status {
            Status::Continue
        }
    }

    /// One generic binder serves every backend; no per-toolkit `Gui` impl.
    fn bind<B: GuiBackend>() -> Gui<HostPlugin<B>> {
        Gui {
            is_api_supported: |_, _, _| true,
            get_preferred_api: |_| None,
            create: |p, api, _floating| p.backend.create(api),
            destroy: |p| p.backend.destroy(),
            set_scale: |p, scale| p.backend.set_scale(scale),
            get_size: |p| p.backend.get_size(),
            can_resize: |p| p.backend.can_resize(),
            get_resize_hints: |p| p.backend.resize_hints(),
            adjust_size: |p, size| p.backend.adjust_size(size),
            set_size: |p, w, h| p.backend.set_size(w, h),
            set_parent: |p, parent| p.backend.set_parent(parent),
            show: |p| p.backend.show(),
            hide: |p| p.backend.hide(),
            set_edit_sink: |p, sink| p.backend.set_edit_sink(sink),
        }
    }

    #[derive(Default)]
    struct FakeBackend {
        created: bool,
    }

    impl GuiBackend for FakeBackend {
        fn create(&mut self, _api: WindowApi) -> bool {
            self.created = true;
            true
        }
        fn destroy(&mut self) {}
        fn set_parent(&mut self, _parent: Option<WindowHandle>) {}
        fn show(&mut self) -> bool {
            true
        }
        fn hide(&mut self) -> bool {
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
    fn generic_backend_binds_to_gui_extension() {
        fn assert_extension<E: Extension>() {}
        assert_extension::<Gui<HostPlugin<FakeBackend>>>();

        let gui = bind::<FakeBackend>();
        let mut plugin = HostPlugin {
            backend: FakeBackend::default(),
        };
        assert!((gui.create)(&mut plugin, WindowApi::X11, false));
        assert!(plugin.backend.created);
        assert_eq!((gui.get_size)(&plugin), Some((200, 100)));
    }
}
