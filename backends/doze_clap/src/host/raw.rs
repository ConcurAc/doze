//! The CLAP FFI trust boundary.
//!
//! Every raw `clap_plugin` dereference and plugin-callback dispatch lives here,
//! behind safe methods on [`RawClapPlugin`]. No other host module touches a
//! CLAP pointer or vtable, so this is the only module allowed to use `unsafe`
//! for outbound calls (the inbound host callbacks live in
//! [`super::library`]).
#![allow(unsafe_code)]

use std::{
    cell::Cell,
    ffi::{CStr, c_char, c_void},
    ptr::{null, null_mut},
    sync::Arc,
};

use clap_sys::{
    events::{
        CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_PARAM_VALUE, clap_event_header,
        clap_event_param_value, clap_input_events, clap_output_events,
    },
    ext::{
        audio_ports::{CLAP_EXT_AUDIO_PORTS, clap_audio_port_info, clap_plugin_audio_ports},
        gui::{CLAP_EXT_GUI, clap_gui_resize_hints, clap_plugin_gui, clap_window, clap_window_handle},
        latency::{CLAP_EXT_LATENCY, clap_plugin_latency},
        params::{CLAP_EXT_PARAMS, clap_param_info, clap_plugin_params},
        state::{CLAP_EXT_STATE, clap_plugin_state},
    },
    host::clap_host,
    plugin::clap_plugin,
    process::clap_process,
    stream::{clap_istream, clap_ostream},
    string_sizes::{CLAP_NAME_SIZE, CLAP_PATH_SIZE},
};

use doze_host::{GuiResizeHints, HostError, HostOptions, ParamEvent, ParamEventQueue, WindowApi, WindowHandle};

use super::library::{ClapLibrary, HostData, host_config};

/// A live CLAP plugin: the raw `clap_plugin` pointer plus its host config,
/// refcounted so the `params`/`state`/`gui` handles outlive the instance.
pub(crate) struct RawClapPlugin {
    // Kept alive for the plugin's lifetime; dropped last.
    #[allow(dead_code)]
    library: Arc<ClapLibrary>,
    plugin: *const clap_plugin,
    // Kept alive so the plugin's host callbacks stay valid.
    #[allow(dead_code)]
    host: Box<clap_host>,
    host_data: Box<HostData>,
    active: Cell<bool>,
    // Param sets queued by the control thread, drained by the audio thread.
    events: ParamEventQueue,
    options: HostOptions,
    /// Audio port widths, filled by `validate_ports`; instruments have no
    /// input port (`input_channels == 0`).
    input_channels: Cell<usize>,
    /// Channel count of each output port (main bus first).
    output_ports: Cell<Vec<usize>>,
    /// Block size the plugin was activated with.
    frames: usize,
}

// SAFETY: the plugin pointer is valid for the `RawClapPlugin`'s lifetime, which
// is shared with the owning `Arc<ClapLibrary>`; all fields are heap-stable.
unsafe impl Send for RawClapPlugin {}
unsafe impl Sync for RawClapPlugin {}

impl RawClapPlugin {
    /// Create, validate, and activate the library's first plugin descriptor.
    ///
    /// On any failure after the plugin object is created, the partially-built
    /// value is dropped and [`Drop`] releases the plugin in order.
    pub(crate) fn create(
        library: Arc<ClapLibrary>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        class: usize,
    ) -> Result<Arc<Self>, HostError> {
        // SAFETY: `library.factory` is a valid CLAP factory for the library's
        // lifetime (guaranteed by `ClapLibrary`).
        let factory = unsafe { &*library.factory };

        // SAFETY: `get_plugin_count` is a valid factory callback.
        let count =
            unsafe { factory.get_plugin_count.ok_or(HostError::NoPlugin)?(library.factory) };
        if class as u32 >= count {
            return Err(HostError::NoPlugin);
        }
        // SAFETY: `get_plugin_descriptor` is a valid factory callback.
        let descriptor = unsafe {
            factory
                .get_plugin_descriptor
                .ok_or(HostError::NoPlugin)?(library.factory, class as u32)
        };
        if descriptor.is_null() {
            return Err(HostError::NoPlugin);
        }
        // SAFETY: `descriptor` is non-null and points to a stable descriptor.
        let desc = unsafe { &*descriptor };

        let host_data = Box::new(HostData::new());
        if let Some(gui_host) = library.gui_host() {
            host_data.set_gui_host(gui_host);
        }
        if let Some(callbacks) = library.callbacks() {
            host_data.set_callbacks(callbacks);
        }
        let host = Box::new(host_config(&*host_data as *const HostData as *mut c_void));
        let create = factory.create_plugin.ok_or(HostError::NoPlugin)?;
        // SAFETY: `create` is the factory callback; `library.factory`, `host`,
        // and `desc.id` are all valid for this call.
        let plugin = unsafe { create(library.factory, host.as_ref() as *const clap_host, desc.id) };
        if plugin.is_null() {
            return Err(HostError::NoPlugin);
        }

        let library_options = library.options();
        let inner = Arc::new(Self {
            library,
            plugin,
            host,
            host_data,
            active: Cell::new(false),
            events: ParamEventQueue::new(library_options.param_queue_capacity),
            options: library_options,
            input_channels: Cell::new(0),
            output_ports: Cell::new(Vec::new()),
            frames,
        });

        // SAFETY: `inner.plugin` is a valid, live plugin pointer.
        let plugin_ref = unsafe { &*inner.plugin };
        // SAFETY: `init` is the plugin callback and `inner.plugin` is valid.
        if !unsafe { plugin_ref.init.ok_or(HostError::Init)?(inner.plugin) } {
            return Err(HostError::Init);
        }

        // Extensions may only be queried after `init`.
        inner.validate_ports(channels)?;
        inner.host_data.set_plugin(inner.plugin);

        let activate = plugin_ref.activate.ok_or(HostError::Activate)?;
        // SAFETY: `activate` is the plugin callback and `inner.plugin` is valid.
        if !unsafe { activate(inner.plugin, sample_rate, frames as u32, frames as u32) } {
            return Err(HostError::Activate);
        }
        let start = plugin_ref.start_processing.ok_or(HostError::Activate)?;
        // SAFETY: `start_processing` is the plugin callback.
        if !unsafe { start(inner.plugin) } {
            return Err(HostError::Activate);
        }
        inner.active.set(true);
        Ok(inner)
    }

    fn validate_ports(&self, channels: usize) -> Result<(), HostError> {
        // SAFETY: `self.plugin` is a valid, live plugin pointer.
        let plugin = unsafe { &*self.plugin };
        let get_extension = plugin.get_extension.ok_or(HostError::Ports)?;
        // SAFETY: `get_extension` is the plugin callback and `self.plugin` is
        // valid; `CLAP_EXT_AUDIO_PORTS` is a static C string.
        let ext = unsafe { get_extension(self.plugin, CLAP_EXT_AUDIO_PORTS.as_ptr()) };
        if ext.is_null() {
            return Err(HostError::Ports);
        }
        // SAFETY: a non-null result points to a valid `clap_plugin_audio_ports`.
        let ports = unsafe { &*(ext as *const clap_plugin_audio_ports) };
        let count = ports.count.ok_or(HostError::Ports)?;
        let get = ports.get.ok_or(HostError::Ports)?;

        // SAFETY: `count` is the plugin callback and `self.plugin` is valid.
        let inputs = unsafe { count(self.plugin, true) };
        // SAFETY: `count` is the plugin callback and `self.plugin` is valid.
        let outputs = unsafe { count(self.plugin, false) };
        // One (optional) input port and at least one output port. Instruments
        // like Surge expose extra auxiliary outputs; the host must still supply
        // a buffer for every advertised port.
        if outputs == 0 || inputs > 1 {
            return Err(HostError::Ports);
        }

        let mut info = clap_audio_port_info {
            id: 0,
            name: [0; CLAP_NAME_SIZE],
            flags: 0,
            channel_count: 0,
            port_type: null(),
            in_place_pair: 0,
        };
        let input_channels = if inputs == 1 {
            // SAFETY: `get` is the plugin callback and `info` is a live out-param.
            if !unsafe { get(self.plugin, 0, true, &mut info) } {
                return Err(HostError::Ports);
            }
            info.channel_count
        } else {
            0
        };
        let mut output_ports = Vec::with_capacity(outputs as usize);
        for port in 0..outputs {
            // SAFETY: `get` is the plugin callback and `info` is a live out-param.
            if !unsafe { get(self.plugin, port, false, &mut info) } {
                return Err(HostError::Ports);
            }
            output_ports.push(info.channel_count as usize);
        }
        let main_channels = output_ports[0];
        if main_channels != channels {
            return Err(HostError::Channels {
                expected: channels,
                got: main_channels as u32,
            });
        }
        if input_channels != 0 && input_channels as usize != main_channels {
            return Err(HostError::Ports);
        }
        self.input_channels.set(input_channels as usize);
        self.output_ports.set(output_ports);
        Ok(())
    }

    /// Channels on the plugin's input port (0 for instruments).
    pub(crate) fn input_channels(&self) -> usize {
        self.input_channels.get()
    }

    /// Block size the plugin was activated with.
    pub(crate) fn frames(&self) -> usize {
        self.frames
    }

    /// Channel count of every output port (the main bus is index 0).
    pub(crate) fn output_ports(&self) -> Vec<usize> {
        self.output_ports.take()
    }

    /// Fetch a plugin extension vtable, or `None` when the plugin lacks it.
    fn extension<T: Copy>(&self, id: *const c_char) -> Option<T> {
        // SAFETY: `self.plugin` is a valid, live plugin pointer.
        let get_extension = unsafe { (*self.plugin).get_extension? };
        // SAFETY: `get_extension` is the plugin callback and `self.plugin` is
        // valid; `id` is a static NUL-terminated extension id.
        let ext = unsafe { get_extension(self.plugin, id) };
        if ext.is_null() {
            return None;
        }
        // SAFETY: a non-null result for a known extension id is a valid vtable
        // of the requested kind.
        Some(unsafe { *(ext as *const T) })
    }

    /// Record the first thread that renders this instance as the audio thread.
    pub(crate) fn mark_audio_thread(&self) {
        self.host_data.mark_audio_thread();
    }

    /// Queue a plain-value parameter change for the next process block.
    pub(crate) fn queue_param(&self, id: u32, plain: f64) -> bool {
        self.events.push(ParamEvent { id, value: plain })
    }

    /// The limits this instance was created with.
    pub(crate) fn options(&self) -> HostOptions {
        self.options
    }

    /// Drain queued parameter changes into `out` as CLAP param-value events.
    /// Returns how many were written.
    pub(crate) fn take_param_events(&self, out: &mut [clap_event_param_value]) -> usize {
        let mut written = 0;
        while written < out.len() {
            let Some(event) = self.events.pop() else {
                break;
            };
            out[written] = clap_event_param_value {
                header: clap_event_header {
                    size: std::mem::size_of::<clap_event_param_value>() as u32,
                    time: 0,
                    space_id: CLAP_CORE_EVENT_SPACE_ID,
                    type_: CLAP_EVENT_PARAM_VALUE,
                    flags: 0,
                },
                param_id: event.id,
                cookie: null_mut(),
                note_id: -1,
                port_index: -1,
                channel: -1,
                key: -1,
                value: event.value,
            };
            written += 1;
        }
        written
    }

    // -- parameters ---------------------------------------------------------

    /// Number of parameters, or `0` when the plugin exposes no `clap.params`.
    pub(crate) fn param_count(&self) -> usize {
        let Some(params) = self.extension::<clap_plugin_params>(CLAP_EXT_PARAMS.as_ptr()) else {
            return 0;
        };
        match params.count {
            // SAFETY: `count` is the plugin callback and `self.plugin` is valid.
            Some(count) => unsafe { count(self.plugin) as usize },
            None => 0,
        }
    }

    /// Metadata for the parameter at `index`.
    pub(crate) fn param_info(&self, index: u32) -> Option<RawParamInfo> {
        let params = self.extension::<clap_plugin_params>(CLAP_EXT_PARAMS.as_ptr())?;
        let get_info = params.get_info?;
        let mut raw = clap_param_info {
            id: 0,
            flags: 0,
            cookie: null_mut(),
            name: [0; CLAP_NAME_SIZE],
            module: [0; CLAP_PATH_SIZE],
            min_value: 0.0,
            max_value: 0.0,
            default_value: 0.0,
        };
        // SAFETY: `get_info` is the plugin callback, `self.plugin` is valid, and
        // `raw` is a live out-param.
        if !unsafe { get_info(self.plugin, index, &mut raw) } {
            return None;
        }
        // SAFETY: the plugin writes a NUL-terminated name into `raw.name`.
        let name = unsafe { CStr::from_ptr(raw.name.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        Some(RawParamInfo {
            id: raw.id,
            flags: raw.flags,
            name,
            min: raw.min_value,
            max: raw.max_value,
            default: raw.default_value,
        })
    }

    /// Read the plain value of parameter `id`.
    pub(crate) fn param_value(&self, id: u32, out: &mut f64) -> bool {
        let Some(params) = self.extension::<clap_plugin_params>(CLAP_EXT_PARAMS.as_ptr()) else {
            return false;
        };
        let Some(get_value) = params.get_value else {
            return false;
        };
        // SAFETY: `get_value` is the plugin callback, `self.plugin` is valid,
        // and `out` is a live out-param.
        unsafe { get_value(self.plugin, id, out) }
    }

    /// Render the plain value of parameter `id` as text, or `None` when the
    /// plugin produces none.
    pub(crate) fn param_text(&self, id: u32, plain: f64) -> Option<String> {
        let params = self.extension::<clap_plugin_params>(CLAP_EXT_PARAMS.as_ptr())?;
        let value_to_text = params.value_to_text?;
        let mut buf = [0 as c_char; 256];
        // SAFETY: `value_to_text` is the plugin callback, `self.plugin` is
        // valid, and `buf` is a live out-buffer.
        if !unsafe { value_to_text(self.plugin, id, plain, buf.as_mut_ptr(), buf.len() as u32) } {
            return None;
        }
        // SAFETY: the plugin writes a NUL-terminated string into `buf`.
        Some(unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned())
    }

    // -- state --------------------------------------------------------------

    /// Whether the plugin exposes `clap.state`.
    pub(crate) fn has_state(&self) -> bool {
        self.extension::<clap_plugin_state>(CLAP_EXT_STATE.as_ptr()).is_some()
    }

    /// Serialize the plugin's state, or `None` on failure.
    pub(crate) fn save_state(&self) -> Option<Vec<u8>> {
        let state = self.extension::<clap_plugin_state>(CLAP_EXT_STATE.as_ptr())?;
        let save = state.save?;
        let mut bytes = Vec::new();
        let stream = clap_ostream {
            ctx: &mut bytes as *mut Vec<u8> as *mut c_void,
            write: Some(stream_write),
        };
        // SAFETY: `save` is the plugin callback, `self.plugin` is valid, and
        // `stream` outlives the call.
        if unsafe { save(self.plugin, &stream) } {
            Some(bytes)
        } else {
            None
        }
    }

    /// Deserialize `data` into the plugin's state.
    pub(crate) fn load_state(&self, data: &[u8]) -> bool {
        let Some(state) = self.extension::<clap_plugin_state>(CLAP_EXT_STATE.as_ptr()) else {
            return false;
        };
        let Some(load) = state.load else {
            return false;
        };
        let mut input = InStream {
            data: data.to_vec(),
            pos: 0,
        };
        let stream = clap_istream {
            ctx: &mut input as *mut InStream as *mut c_void,
            read: Some(stream_read),
        };
        // SAFETY: `load` is the plugin callback, `self.plugin` is valid, and
        // `stream` outlives the call.
        unsafe { load(self.plugin, &stream) }
    }

    // -- GUI ----------------------------------------------------------------

    /// Whether the plugin exposes `clap.gui`.
    pub(crate) fn has_gui(&self) -> bool {
        self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr()).is_some()
    }

    pub(crate) fn gui_create(&self, api: WindowApi, is_floating: bool) -> bool {
        let Some(gui) = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr()) else {
            return false;
        };
        let Some(create) = gui.create else {
            return false;
        };
        // SAFETY: `create` is present and `self.plugin` is valid; `api` is a
        // static C string.
        unsafe { create(self.plugin, api_cstr(api).as_ptr(), is_floating) }
    }

    pub(crate) fn gui_destroy(&self) {
        let Some(gui) = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr()) else {
            return;
        };
        let Some(destroy) = gui.destroy else {
            return;
        };
        // SAFETY: `destroy` is present and `self.plugin` is valid.
        unsafe { destroy(self.plugin) };
    }

    pub(crate) fn gui_set_parent(&self, parent: Option<WindowHandle>) {
        let Some(gui) = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr()) else {
            return;
        };
        let Some(set_parent) = gui.set_parent else {
            return;
        };
        let Some(parent) = parent else {
            // SAFETY: `set_parent` is present and `self.plugin` is valid; null
            // detaches to a floating window.
            unsafe { set_parent(self.plugin, null()) };
            return;
        };
        let window = clap_window {
            api: api_cstr(parent.api).as_ptr(),
            specific: clap_window_handle {
                ptr: parent.handle as *mut c_void,
            },
        };
        // SAFETY: `set_parent` is present, `self.plugin` is valid, and `window`
        // is a live local describing the host window.
        unsafe { set_parent(self.plugin, &window) };
    }

    pub(crate) fn gui_show(&self) -> bool {
        let Some(gui) = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr()) else {
            return false;
        };
        let Some(show) = gui.show else {
            return false;
        };
        // SAFETY: `show` is present and `self.plugin` is valid.
        unsafe { show(self.plugin) }
    }

    pub(crate) fn gui_hide(&self) -> bool {
        let Some(gui) = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr()) else {
            return false;
        };
        let Some(hide) = gui.hide else {
            return false;
        };
        // SAFETY: `hide` is present and `self.plugin` is valid.
        unsafe { hide(self.plugin) }
    }

    pub(crate) fn gui_set_size(&self, width: u32, height: u32) -> bool {
        let Some(gui) = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr()) else {
            return false;
        };
        let Some(set_size) = gui.set_size else {
            return false;
        };
        // SAFETY: `set_size` is present and `self.plugin` is valid.
        unsafe { set_size(self.plugin, width, height) }
    }

    pub(crate) fn gui_get_size(&self) -> Option<(u32, u32)> {
        let gui = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr())?;
        let get_size = gui.get_size?;
        let (mut width, mut height) = (0, 0);
        // SAFETY: `get_size` is present, `self.plugin` is valid, and the
        // out-params point at live locals.
        unsafe { get_size(self.plugin, &mut width, &mut height) }.then_some((width, height))
    }

    pub(crate) fn gui_get_preferred_api(&self) -> Option<(WindowApi, bool)> {
        let gui = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr())?;
        let get_preferred_api = gui.get_preferred_api?;
        let mut api = null();
        let mut floating = false;
        // SAFETY: the plugin may only query for the plugin object handed to it.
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

    pub(crate) fn gui_can_resize(&self) -> bool {
        let Some(gui) = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr()) else {
            return false;
        };
        let Some(can_resize) = gui.can_resize else {
            return false;
        };
        // SAFETY: the plugin may only query for the plugin object handed to it.
        unsafe { can_resize(self.plugin) }
    }

    pub(crate) fn gui_get_resize_hints(&self) -> Option<GuiResizeHints> {
        let gui = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr())?;
        let get_resize_hints = gui.get_resize_hints?;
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

    pub(crate) fn gui_adjust_size(&self, size: &mut (u32, u32)) -> bool {
        let Some(gui) = self.extension::<clap_plugin_gui>(CLAP_EXT_GUI.as_ptr()) else {
            return true;
        };
        let Some(adjust_size) = gui.adjust_size else {
            return true;
        };
        // SAFETY: the plugin may only query for the plugin object handed to it.
        unsafe { adjust_size(self.plugin, &mut size.0, &mut size.1) }
    }

    // -- processing ---------------------------------------------------------

    /// Run the plugin's `process` callback. The caller supplies live buffers
    /// and event tables in `process`; they must outlive the call.
    pub(crate) fn process(&self, process: &clap_process) {
        // SAFETY: `self.plugin` is a valid, live plugin pointer.
        if let Some(process_fn) = unsafe { (*self.plugin).process } {
            // SAFETY: `process_fn` is the plugin's process callback; all buffers
            // and pointers in `process` are live for the call.
            unsafe { process_fn(self.plugin, process) };
        }
    }

    /// The plugin's reported latency, or `0` when it exposes none.
    pub(crate) fn latency(&self) -> usize {
        // SAFETY: `self.plugin` is a valid, live plugin pointer.
        unsafe { plugin_latency(self.plugin) }
    }
}

/// The `clap.latency` of `plugin`, or `0` when it exposes none.
///
/// # Safety
/// `plugin` must be null or a valid, live `clap_plugin` for the call.
unsafe fn plugin_latency(plugin: *const clap_plugin) -> usize {
    // SAFETY: `plugin` is valid per the caller contract.
    let Some(get_extension) = (unsafe { (*plugin).get_extension }) else {
        return 0;
    };
    // SAFETY: `get_extension` is the plugin callback and `plugin` is valid.
    let ext = unsafe { get_extension(plugin, CLAP_EXT_LATENCY.as_ptr()) };
    if ext.is_null() {
        return 0;
    }
    // SAFETY: a non-null result points to a valid `clap_plugin_latency`.
    let latency = unsafe { *(ext as *const clap_plugin_latency) };
    let Some(get) = latency.get else {
        return 0;
    };
    // SAFETY: `get` is the plugin callback and `plugin` is valid.
    unsafe { get(plugin) as usize }
}

impl Drop for RawClapPlugin {
    fn drop(&mut self) {
        // Timers call back into the plugin, so they must be gone first.
        self.host_data.stop_timers();
        // SAFETY: `self.plugin` is a valid, live plugin pointer owned by this
        // value; the lifecycle callbacks are invoked in the required order.
        unsafe {
            let plugin = &*self.plugin;
            if self.active.get() {
                if let Some(stop) = plugin.stop_processing {
                    stop(self.plugin);
                }
                if let Some(deactivate) = plugin.deactivate {
                    deactivate(self.plugin);
                }
            }
            if let Some(destroy) = plugin.destroy {
                destroy(self.plugin);
            }
        }
        // `library` (Arc) is dropped after this, deiniting only when last.
    }
}

/// Metadata for one parameter, extracted from the raw `clap_param_info` so the
/// caller never touches CLAP string pointers.
pub(crate) struct RawParamInfo {
    pub(crate) id: u32,
    pub(crate) flags: u32,
    pub(crate) name: String,
    pub(crate) min: f64,
    pub(crate) max: f64,
    pub(crate) default: f64,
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

/// `clap_ostream.write` callback: append to the `Vec<u8>` in `ctx`.
///
/// # Safety
/// The plugin passes the stream it was handed, whose `ctx` is a live `Vec<u8>`
/// for the duration of the `save` call.
unsafe extern "C" fn stream_write(
    stream: *const clap_ostream,
    buffer: *const c_void,
    size: u64,
) -> i64 {
    // SAFETY: the plugin guarantees `size` readable bytes at `buffer`.
    let data = unsafe { std::slice::from_raw_parts(buffer as *const u8, size as usize) };
    // SAFETY: `stream` is the stream handed to the plugin; `ctx` is live.
    let out = unsafe { &mut *((*stream).ctx as *mut Vec<u8>) };
    out.extend_from_slice(data);
    size as i64
}

/// Reader state handed to the plugin through `clap_istream::ctx`.
struct InStream {
    data: Vec<u8>,
    pos: usize,
}

/// `clap_istream.read` callback: copy from the `InStream` in `ctx`.
///
/// # Safety
/// The plugin passes the stream it was handed, whose `ctx` is a live `InStream`
/// for the duration of the `load` call.
unsafe extern "C" fn stream_read(
    stream: *const clap_istream,
    buffer: *mut c_void,
    size: u64,
) -> i64 {
    // SAFETY: `stream` is the stream handed to the plugin; `ctx` is live.
    let input = unsafe { &mut *((*stream).ctx as *mut InStream) };
    let remaining = input.data.len() - input.pos;
    let n = (size as usize).min(remaining);
    // SAFETY: `buffer` has room for `size` bytes and `n <= size`; the source
    // slice is in range because `n <= remaining`.
    unsafe {
        std::ptr::copy_nonoverlapping(input.data[input.pos..].as_ptr(), buffer as *mut u8, n);
    }
    input.pos += n;
    n as i64
}

/// Parameter-event table handed to the plugin as `clap_input_events`; its
/// `ctx` points here for the duration of one process call.
pub(crate) struct InputEventBuf {
    pub(crate) events: Vec<clap_event_param_value>,
    capacity: usize,
}

impl InputEventBuf {
    /// A table with room for `capacity` parameter events per block.
    pub(crate) fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            events: Vec::with_capacity(capacity),
            capacity,
        }
    }

    /// Reset the table to hold room for up to its configured capacity of
    /// zeroed events.
    pub(crate) fn clear(&mut self) {
        self.events.clear();
        // SAFETY: `clap_event_param_value` is plain data; a zeroed value is a
        // valid (size-0) event that `take_param_events` fully overwrites.
        self.events
            .resize_with(self.capacity, || unsafe { std::mem::zeroed() });
    }
}

/// `clap_input_events.size` callback.
///
/// # Safety
/// `list` is the `clap_input_events` handed to the plugin; its `ctx` points at
/// the live [`InputEventBuf`] for the duration of the process call.
pub(crate) unsafe extern "C" fn events_size(list: *const clap_input_events) -> u32 {
    // SAFETY: `list` is valid per the CLAP contract.
    let ctx = unsafe { (*list).ctx };
    if ctx.is_null() {
        return 0;
    }
    // SAFETY: `ctx` is the buffer the host set on this `clap_input_events`.
    let buf = unsafe { &*(ctx as *const InputEventBuf) };
    buf.events.len() as u32
}

/// `clap_input_events.get` callback.
///
/// # Safety
/// `list` is the `clap_input_events` handed to the plugin; its `ctx` points at
/// the live [`InputEventBuf`] for the duration of the process call.
pub(crate) unsafe extern "C" fn events_get(
    list: *const clap_input_events,
    index: u32,
) -> *const clap_event_header {
    // SAFETY: `list` is valid per the CLAP contract.
    let ctx = unsafe { (*list).ctx };
    if ctx.is_null() {
        return null();
    }
    // SAFETY: `ctx` is the buffer the host set on this `clap_input_events`.
    let buf = unsafe { &*(ctx as *const InputEventBuf) };
    buf.events
        .get(index as usize)
        .map_or(null(), |event| &event.header as *const clap_event_header)
}

/// `clap_output_events.try_push` callback.
///
/// ponytail: output events are dropped. CLAP's plugin is its own controller, so
/// its `params.get_value` already reflects plugin-driven changes; nothing in
/// the host consumes output events yet. Add a listener sink when a host wants
/// live automation feedback.
///
/// # Safety
/// `_list`/`_event` are unused.
pub(crate) unsafe extern "C" fn events_try_push(
    _list: *const clap_output_events,
    _event: *const clap_event_header,
) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use std::ffi::c_char;

    use clap_sys::ext::latency::clap_plugin_latency;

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

    static LATENCY_EXT: clap_plugin_latency = clap_plugin_latency {
        get: Some(fake_get_latency),
    };

    unsafe extern "C" fn fake_get_latency(_plugin: *const clap_plugin) -> u32 {
        128
    }

    unsafe extern "C" fn fake_get_extension(
        _plugin: *const clap_plugin,
        id: *const c_char,
    ) -> *const c_void {
        // SAFETY: the plugin calls `get_extension` with a valid C string id.
        let id = unsafe { CStr::from_ptr(id) };
        if id == CLAP_EXT_LATENCY {
            &LATENCY_EXT as *const clap_plugin_latency as *const c_void
        } else {
            null()
        }
    }

    #[test]
    fn latency_comes_from_extension() {
        // SAFETY: zero-initialized `clap_plugin`; only `get_extension` is read.
        let mut plugin: clap_plugin = unsafe { std::mem::zeroed() };
        plugin.get_extension = Some(fake_get_extension);
        assert_eq!(unsafe { plugin_latency(&plugin) }, 128);
    }

    #[test]
    fn latency_defaults_to_zero_without_extension() {
        // SAFETY: zero-initialized `clap_plugin`; `get_extension` is null.
        let plugin: clap_plugin = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { plugin_latency(&plugin) }, 0);
    }
}
