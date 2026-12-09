//! Loading CLAP libraries and the host-side callbacks a plugin calls back
//! into. This module is the inbound FFI boundary: it opens shared libraries
//! and hosts the `clap_host` vtable functions, so `unsafe` is allowed here.

#![allow(unsafe_code)]

use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    path::{Path, PathBuf},
    ptr::null,
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicU32, AtomicPtr, Ordering},
    },
};

use clap_sys::{
    entry::clap_plugin_entry,
    ext::{
        gui::{CLAP_EXT_GUI, clap_host_gui},
        log::{CLAP_EXT_LOG, clap_host_log},
        thread_check::{CLAP_EXT_THREAD_CHECK, clap_host_thread_check},
        timer_support::{
            CLAP_EXT_TIMER_SUPPORT, clap_host_timer_support, clap_plugin_timer_support,
        },
    },
    factory::plugin_factory::{CLAP_PLUGIN_FACTORY_ID, clap_plugin_factory},
    host::clap_host,
    plugin::{clap_plugin, clap_plugin_descriptor},
    version::CLAP_VERSION,
};

use doze_host::{
    GuiHost, HostCallbacks, HostError, HostOptions, LogLevel, PluginDescriptor,
    extensions::thread_check::{ThreadCheck, ThreadFlags},
};

use super::instance::ClapInstance;

/// A loaded CLAP library. Kept alive by the instances it creates; `deinit`
/// runs once, when the last instance is dropped.
pub struct ClapLibrary {
    _library: libloading::Library,
    entry: *const clap_plugin_entry,
    pub(crate) factory: *const clap_plugin_factory,
    // Host sinks installed once, before instances are created.
    gui_host: OnceLock<Arc<dyn GuiHost>>,
    callbacks: OnceLock<Arc<dyn HostCallbacks>>,
    options: OnceLock<HostOptions>,
}

// SAFETY: the library is initialised once and never mutated afterwards; the raw
// entry/factory pointers are read-only and stay valid for the library's life.
unsafe impl Send for ClapLibrary {}
// SAFETY: same as above; shared access only reads the immutable pointers.
unsafe impl Sync for ClapLibrary {}

impl ClapLibrary {
    /// Open `path` and call the CLAP entry `init` once.
    ///
    /// `path` may be a `.clap` file or a bundle directory; bundles are resolved
    /// to their inner library first. Loads of the same module share one
    /// `ClapLibrary` while any instance of it lives, so `init` runs once per
    /// module instead of once per load.
    pub fn load(path: &Path) -> Result<Arc<Self>, HostError> {
        static CACHE: OnceLock<Mutex<HashMap<PathBuf, Weak<ClapLibrary>>>> = OnceLock::new();
        let binary = doze_host::discovery::resolve_binary(path)
            .ok_or_else(|| HostError::Load(format!("no library in {}", path.display())))?;
        let canon = std::fs::canonicalize(&binary).unwrap_or_else(|_| binary.clone());

        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let mut cache = cache.lock().unwrap();
        if let Some(library) = cache.get(&canon).and_then(Weak::upgrade) {
            return Ok(library);
        }
        let library = Self::load_uncached(&canon)?;
        cache.insert(canon, Arc::downgrade(&library));
        Ok(library)
    }

    fn load_uncached(path: &Path) -> Result<Arc<Self>, HostError> {
        // SAFETY: `path` was supplied by the caller; opening a shared library
        // is unsafe only against concurrent mutation of the file.
        let library = unsafe { libloading::Library::new(path) }
            .map_err(|e| HostError::Load(e.to_string()))?;

        let entry: *const clap_plugin_entry = {
            // SAFETY: `clap_entry` is the documented CLAP entry symbol; the
            // returned symbol is valid while `library` is alive.
            let symbol = unsafe { library.get::<*const clap_plugin_entry>(b"clap_entry\0") }
                .map_err(|_| HostError::Unsupported)?;
            *symbol
        };
        if entry.is_null() {
            return Err(HostError::Unsupported);
        }

        let cpath = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|_| HostError::Load("path contains NUL".into()))?;
        // SAFETY: `entry` is a valid CLAP entry pointer (checked non-null).
        let init = unsafe { (*entry).init }.ok_or(HostError::Init)?;
        // SAFETY: `init` is the entry callback and `cpath` is a valid C string.
        if !unsafe { init(cpath.as_ptr()) } {
            return Err(HostError::Init);
        }

        // SAFETY: `entry` is a valid CLAP entry pointer.
        let get_factory = unsafe { (*entry).get_factory }.ok_or(HostError::Unsupported)?;
        // SAFETY: `get_factory` is the entry callback and `CLAP_PLUGIN_FACTORY_ID`
        // is a static C string.
        let factory = unsafe { get_factory(CLAP_PLUGIN_FACTORY_ID.as_ptr()) };
        if factory.is_null() {
            // SAFETY: `entry` is valid; `init` succeeded above so `deinit` is
            // legal to call.
            unsafe {
                if let Some(deinit) = (*entry).deinit {
                    deinit();
                }
            }
            return Err(HostError::Unsupported);
        }

        Ok(Arc::new(Self {
            _library: library,
            entry,
            factory: factory as *const clap_plugin_factory,
            gui_host: OnceLock::new(),
            callbacks: OnceLock::new(),
            options: OnceLock::new(),
        }))
    }

    /// Install the GUI-request sink for every future instance. Later calls ignored.
    pub fn set_gui_host(&self, host: Arc<dyn GuiHost>) {
        let _ = self.gui_host.set(host);
    }

    /// Install the restart/process/callback sink for every future instance.
    pub fn set_callbacks(&self, callbacks: Arc<dyn HostCallbacks>) {
        let _ = self.callbacks.set(callbacks);
    }

    /// Override the parameter-event limits for every future instance.
    /// Later calls ignored.
    pub fn set_options(&self, options: HostOptions) {
        let _ = self.options.set(options);
    }

    /// The active limits: [`HostOptions::default`] unless [`set_options`](Self::set_options) ran.
    pub(crate) fn options(&self) -> HostOptions {
        self.options.get().copied().unwrap_or_default()
    }

    pub(crate) fn gui_host(&self) -> Option<Arc<dyn GuiHost>> {
        self.gui_host.get().cloned()
    }

    pub(crate) fn callbacks(&self) -> Option<Arc<dyn HostCallbacks>> {
        self.callbacks.get().cloned()
    }

    /// Create, validate and activate the first plugin descriptor.
    pub fn instantiate(
        self: &Arc<Self>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
    ) -> Result<ClapInstance, HostError> {
        self.instantiate_class(sample_rate, channels, frames, 0)
    }

    /// Create, validate and activate the plugin descriptor at `class`.
    pub fn instantiate_class(
        self: &Arc<Self>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        class: usize,
    ) -> Result<ClapInstance, HostError> {
        ClapInstance::create(self.clone(), sample_rate, channels, frames, class)
    }

    /// Metadata for every plugin in the library, without instantiation.
    pub fn descriptors(&self) -> Vec<PluginDescriptor> {
        // SAFETY: `factory` is valid for this library's lifetime.
        let factory = unsafe { &*self.factory };
        let (Some(count), Some(get_descriptor)) =
            (factory.get_plugin_count, factory.get_plugin_descriptor)
        else {
            return Vec::new();
        };
        // SAFETY: `count` is the factory callback and `self.factory` is valid.
        (0..unsafe { count(self.factory) })
            .filter_map(|index| {
                // SAFETY: `get_descriptor` is the factory callback and `index`
                // is below its reported count.
                let descriptor = unsafe { get_descriptor(self.factory, index) };
                // SAFETY: a non-null result points to a live descriptor owned
                // by the library.
                unsafe { descriptor.as_ref() }
            })
            .map(|descriptor: &clap_plugin_descriptor| PluginDescriptor {
                id: cstr_or_empty(descriptor.id),
                name: cstr_or_empty(descriptor.name),
                vendor: cstr_or_empty(descriptor.vendor),
                version: cstr_or_empty(descriptor.version),
                category: first_feature(descriptor.features),
            })
            .collect()
    }
}

/// Read a NUL-terminated string, or `""` when the pointer is null.
fn cstr_or_empty(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: non-null CLAP strings are NUL-terminated and owned by the plugin.
    unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
}

/// Read the first entry of a null-terminated CLAP feature list.
fn first_feature(features: *const *const c_char) -> Option<String> {
    if features.is_null() {
        return None;
    }
    // SAFETY: the list is null-terminated and owned by the plugin.
    let first = unsafe { *features };
    (!first.is_null()).then(|| cstr_or_empty(first))
}

impl Drop for ClapLibrary {
    fn drop(&mut self) {
        // SAFETY: `entry` is a valid CLAP entry pointer and `init` succeeded, so
        // `deinit` is legal to call exactly once here.
        unsafe {
            if let Some(deinit) = (*self.entry).deinit {
                deinit();
            }
        }
    }
}

pub(crate) fn host_config(data: *mut c_void) -> clap_host {
    clap_host {
        clap_version: CLAP_VERSION,
        host_data: data,
        name: c"doze".as_ptr(),
        vendor: c"doze".as_ptr(),
        url: c"https://github.com/ConcurAc/doze".as_ptr(),
        version: c"0.1.0".as_ptr(),
        get_extension: Some(host_get_extension),
        request_restart: Some(host_request_restart),
        request_process: Some(host_request_process),
        request_callback: Some(host_request_callback),
    }
}

/// Per-instance host state reachable from the CLAP host callbacks.
pub(crate) struct HostData {
    threads: ThreadFlags,
    gui_host: OnceLock<Arc<dyn GuiHost>>,
    callbacks: OnceLock<Arc<dyn HostCallbacks>>,
    timers: Arc<TimerHub>,
}

impl HostData {
    pub(crate) fn new() -> Self {
        Self {
            threads: ThreadFlags::new(),
            gui_host: OnceLock::new(),
            callbacks: OnceLock::new(),
            timers: Arc::new(TimerHub::default()),
        }
    }

    /// Point the timer callbacks at the live plugin and let them start firing.
    pub(crate) fn set_plugin(&self, plugin: *const clap_plugin) {
        self.timers.plugin.store(plugin as *mut clap_plugin, Ordering::Release);
    }

    /// Stop and join every registered timer; call before destroying the plugin.
    pub(crate) fn stop_timers(&self) {
        self.timers.plugin.store(std::ptr::null_mut(), Ordering::Release);
        self.timers.stop_all();
    }

    /// Record the first thread that renders this instance as the audio thread.
    pub(crate) fn mark_audio_thread(&self) {
        self.threads.mark_audio_thread();
    }

    /// Install the sink that receives this instance's GUI requests.
    pub(crate) fn set_gui_host(&self, host: Arc<dyn GuiHost>) {
        let _ = self.gui_host.set(host);
    }

    /// The installed GUI-request sink, if the host set one.
    pub(crate) fn gui_host(&self) -> Option<&Arc<dyn GuiHost>> {
        self.gui_host.get()
    }

    /// Install the sink that receives this instance's restart/process/callback
    /// requests.
    pub(crate) fn set_callbacks(&self, callbacks: Arc<dyn HostCallbacks>) {
        let _ = self.callbacks.set(callbacks);
    }

    /// The installed request sink, if the host set one.
    pub(crate) fn callbacks(&self) -> Option<&Arc<dyn HostCallbacks>> {
        self.callbacks.get()
    }
}

/// Registered `clap.timer-support` timers for one plugin instance.
///
/// Callbacks are queued by period and fired from [`doze_host::pump_timers`] on
/// the host's main thread: DPF-style timers touch UI state and must not run on
/// a timer thread.
#[derive(Default)]
struct TimerHub {
    plugin: AtomicPtr<clap_plugin>,
    timers: Mutex<HashMap<u32, TimerSlot>>,
    next_id: AtomicU32,
    pump: OnceLock<doze_host::TimerPump>,
}

struct TimerSlot {
    on_timer: unsafe extern "C" fn(*const clap_plugin, u32),
    period: std::time::Duration,
    due: std::time::Instant,
}

impl TimerHub {
    fn register(self: &Arc<Self>, period_ms: u32) -> Option<u32> {
        if period_ms == 0 {
            return None;
        }
        let plugin = self.plugin.load(Ordering::Acquire);
        if plugin.is_null() {
            return None;
        }
        // SAFETY: the plugin pointer is live until `stop_timers`.
        let get_extension = unsafe { (*plugin).get_extension? };
        // SAFETY: valid plugin pointer and a static extension id.
        let ext = unsafe { get_extension(plugin, CLAP_EXT_TIMER_SUPPORT.as_ptr()) };
        if ext.is_null() {
            return None;
        }
        // SAFETY: a non-null timer extension points at a valid vtable.
        let on_timer = unsafe { (*(ext as *const clap_plugin_timer_support)).on_timer? };

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let period = std::time::Duration::from_millis(period_ms as u64);
        self.timers.lock().unwrap().insert(
            id,
            TimerSlot {
                on_timer,
                period,
                due: std::time::Instant::now() + period,
            },
        );
        let weak = Arc::downgrade(self);
        let _ = self.pump.set(doze_host::TimerPump::new(move || {
            if let Some(hub) = weak.upgrade() {
                hub.pump();
            }
        }));
        Some(id)
    }

    fn unregister(&self, id: u32) -> bool {
        self.timers.lock().unwrap().remove(&id).is_some()
    }

    fn stop_all(&self) {
        self.timers.lock().unwrap().clear();
    }

    /// Fire every timer whose period elapsed.
    fn pump(&self) {
        let now = std::time::Instant::now();
        let due: Vec<(u32, unsafe extern "C" fn(*const clap_plugin, u32))> = {
            let mut timers = self.timers.lock().unwrap();
            timers
                .iter_mut()
                .filter(|(_, slot)| slot.due <= now)
                .map(|(id, slot)| {
                    slot.due = now + slot.period;
                    (*id, slot.on_timer)
                })
                .collect()
        };
        let plugin = self.plugin.load(Ordering::Acquire);
        if plugin.is_null() {
            return;
        }
        for (id, on_timer) in due {
            // SAFETY: `plugin` is live until `stop_timers`, and `on_timer`
            // came from the plugin's own extension.
            unsafe { on_timer(plugin, id) };
        }
    }
}

/// Recover the [`HostData`] stored in a host's `host_data`.
///
/// # Safety
/// `host` must be a valid `clap_host` whose `host_data` points to a live
/// `HostData` for `'a`.
pub(crate) unsafe fn host_data<'a>(host: *const clap_host) -> Option<&'a HostData> {
    // SAFETY: `host` is valid per the caller contract; `as_ref` handles null,
    // and `host_data` points to a live `HostData`.
    unsafe { ((*host).host_data as *const HostData).as_ref() }
}

static HOST_LOG: clap_host_log = clap_host_log {
    log: Some(host_log),
};

static HOST_THREAD_CHECK: clap_host_thread_check = clap_host_thread_check {
    is_main_thread: Some(is_main_thread),
    is_audio_thread: Some(is_audio_thread),
};

static HOST_TIMER_SUPPORT: clap_host_timer_support = clap_host_timer_support {
    register_timer: Some(host_register_timer),
    unregister_timer: Some(host_unregister_timer),
};

/// `clap_host.get_extension` callback; returns doze's host extension vtables.
///
/// # Safety
/// `_host` is unused; `extension_id` must be null or a valid NUL-terminated C
/// string.
unsafe extern "C" fn host_get_extension(
    _host: *const clap_host,
    extension_id: *const c_char,
) -> *const c_void {
    if extension_id.is_null() {
        return null();
    }
    // SAFETY: `extension_id` is non-null and a valid NUL-terminated string.
    let id = unsafe { CStr::from_ptr(extension_id) };
    if id == CLAP_EXT_LOG {
        return &HOST_LOG as *const _ as *const c_void;
    }
    if id == CLAP_EXT_THREAD_CHECK {
        return &HOST_THREAD_CHECK as *const _ as *const c_void;
    }
    if id == CLAP_EXT_GUI {
        return &HOST_GUI as *const _ as *const c_void;
    }
    if id == CLAP_EXT_TIMER_SUPPORT {
        return &HOST_TIMER_SUPPORT as *const _ as *const c_void;
    }
    null()
}

/// `clap_host_timer_support.register_timer` callback.
///
/// # Safety
/// `host` must carry a live `HostData`; `timer_id` must be null or writable.
unsafe extern "C" fn host_register_timer(
    host: *const clap_host,
    period_ms: u32,
    timer_id: *mut u32,
) -> bool {
    if timer_id.is_null() {
        return false;
    }
    // SAFETY: `host` is valid per the callback contract.
    let Some(data) = (unsafe { host_data(host) }) else {
        return false;
    };
    let Some(id) = data.timers.register(period_ms) else {
        return false;
    };
    // SAFETY: `timer_id` is non-null and writable.
    unsafe { *timer_id = id };
    true
}

/// `clap_host_timer_support.unregister_timer` callback.
///
/// # Safety
/// `host` must carry a live `HostData`.
unsafe extern "C" fn host_unregister_timer(host: *const clap_host, timer_id: u32) -> bool {
    // SAFETY: `host` is valid per the callback contract.
    unsafe { host_data(host) }.is_some_and(|data| data.timers.unregister(timer_id))
}

/// `clap_host_log.log` callback; forwards plugin log messages to the host's
/// log sink without formatting or allocating.
///
/// The plugin may log from the audio thread, so this callback only borrows the
/// message and hands it to [`HostCallbacks::log`].
///
/// # Safety
/// `host` must be a valid `clap_host` with `HostData` in `host_data`; `msg`
/// must be null or a valid NUL-terminated C string.
unsafe extern "C" fn host_log(
    host: *const clap_host,
    severity: i32,
    msg: *const c_char,
) {
    use clap_sys::ext::log::{
        CLAP_LOG_DEBUG, CLAP_LOG_ERROR, CLAP_LOG_FATAL, CLAP_LOG_INFO, CLAP_LOG_WARNING,
    };
    if msg.is_null() {
        return;
    }
    let level = match severity {
        CLAP_LOG_DEBUG => LogLevel::Debug,
        CLAP_LOG_INFO => LogLevel::Info,
        CLAP_LOG_WARNING => LogLevel::Warn,
        CLAP_LOG_ERROR => LogLevel::Error,
        CLAP_LOG_FATAL => LogLevel::Fatal,
        _ => LogLevel::Debug,
    };
    // SAFETY: `host` is valid per the callback contract.
    let Some(callbacks) = (unsafe { host_data(host) }).and_then(HostData::callbacks) else {
        return;
    };
    // SAFETY: `msg` is non-null and a valid NUL-terminated string for the call.
    callbacks.log(level, unsafe { CStr::from_ptr(msg) });
}

/// `clap_host_thread_check.is_main_thread` callback.
///
/// # Safety
/// `host` must be a valid `clap_host` with `HostData` in `host_data`.
unsafe extern "C" fn is_main_thread(host: *const clap_host) -> bool {
    // SAFETY: `host` is valid per the caller contract.
    unsafe { host_data(host) }.is_some_and(|d| d.threads.is_main_thread())
}

/// `clap_host_thread_check.is_audio_thread` callback.
///
/// # Safety
/// `host` must be a valid `clap_host` with `HostData` in `host_data`.
unsafe extern "C" fn is_audio_thread(host: *const clap_host) -> bool {
    // SAFETY: `host` is valid per the caller contract.
    unsafe { host_data(host) }.is_some_and(|d| d.threads.is_audio_thread())
}

/// Host-side `clap.gui` vtable the plugin calls back into.

/// `clap_host.request_restart` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_request_restart(host: *const clap_host) {
    // SAFETY: `host` is valid per the callback contract.
    if let Some(callbacks) = unsafe { host_data(host) }.and_then(HostData::callbacks) {
        callbacks.restart();
    }
}

/// `clap_host.request_process` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_request_process(host: *const clap_host) {
    // SAFETY: `host` is valid per the callback contract.
    if let Some(callbacks) = unsafe { host_data(host) }.and_then(HostData::callbacks) {
        callbacks.process();
    }
}

/// `clap_host.request_callback` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_request_callback(host: *const clap_host) {
    // SAFETY: `host` is valid per the callback contract.
    if let Some(callbacks) = unsafe { host_data(host) }.and_then(HostData::callbacks) {
        callbacks.callback();
    }
}

/// Host-side `clap.gui` vtable the plugin calls back into.
static HOST_GUI: clap_host_gui = clap_host_gui {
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
unsafe extern "C" fn host_resize_hints_changed(host: *const clap_host) {
    // SAFETY: `host` is valid per the callback contract.
    if let Some(gui) = unsafe { host_data(host) }.and_then(HostData::gui_host) {
        gui.resize_hints_changed();
    }
}

/// `clap_host_gui.request_resize` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_request_resize(host: *const clap_host, width: u32, height: u32) -> bool {
    // SAFETY: `host` is valid per the callback contract.
    unsafe { host_data(host) }
        .and_then(HostData::gui_host)
        .is_some_and(|gui| gui.resize(width, height))
}

/// `clap_host_gui.request_show` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_request_show(host: *const clap_host) -> bool {
    // SAFETY: `host` is valid per the callback contract.
    unsafe { host_data(host) }
        .and_then(HostData::gui_host)
        .is_some_and(|gui| gui.show())
}

/// `clap_host_gui.request_hide` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_request_hide(host: *const clap_host) -> bool {
    // SAFETY: `host` is valid per the callback contract.
    unsafe { host_data(host) }
        .and_then(HostData::gui_host)
        .is_some_and(|gui| gui.hide())
}

/// `clap_host_gui.closed` callback.
///
/// # Safety
/// Called by the CLAP plugin with a valid `clap_host`.
unsafe extern "C" fn host_closed(host: *const clap_host, was_destroyed: bool) {
    // SAFETY: `host` is valid per the callback contract.
    if let Some(gui) = unsafe { host_data(host) }.and_then(HostData::gui_host) {
        gui.closed(was_destroyed);
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;
    use std::sync::Mutex;

    use doze_host::GuiHost;

    use super::*;

    fn host_with(data: *mut c_void) -> clap_host {
        host_config(data)
    }

    fn get(host: &clap_host, id: &std::ffi::CStr) -> *const c_void {
        // SAFETY: `host` is a live host struct and `id` is a valid C string.
        unsafe { host.get_extension.unwrap()(host, id.as_ptr()) }
    }

    #[test]
    fn exposes_log_and_thread_check_only() {
        let host = host_with(std::ptr::null_mut());
        assert!(!get(&host, CLAP_EXT_LOG).is_null());
        assert!(!get(&host, CLAP_EXT_THREAD_CHECK).is_null());
        let other = CString::new("clap.nope").unwrap();
        assert!(get(&host, &other).is_null());
    }

    #[test]
    fn thread_check_tracks_main_and_audio_threads() {
        let data = Box::new(HostData::new());
        let host = host_with(&*data as *const HostData as *mut c_void);
        let check = unsafe { &*(get(&host, CLAP_EXT_THREAD_CHECK) as *const clap_host_thread_check) };

        assert!(unsafe { check.is_main_thread.unwrap()(&host) });
        assert!(!unsafe { check.is_audio_thread.unwrap()(&host) });

        data.mark_audio_thread();
        assert!(unsafe { check.is_audio_thread.unwrap()(&host) });
    }

    #[test]
    fn exposes_gui_extension() {
        let host = host_with(std::ptr::null_mut());
        // SAFETY: `host` is a live host struct and `CLAP_EXT_GUI` is static.
        let got = unsafe { host.get_extension.unwrap()(&host, CLAP_EXT_GUI.as_ptr()) };
        assert!(!got.is_null());
        assert_eq!(got, &HOST_GUI as *const clap_host_gui as *const _);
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
    fn gui_callbacks_dispatch_to_installed_sink() {
        let data = HostData::new();
        let rec = Arc::new(RecordingGui::default());
        data.set_gui_host(rec.clone());
        let host = host_with(&data as *const HostData as *mut _);
        let gui = &HOST_GUI;
        // SAFETY: `host` points at the live `HostData` above.
        assert!(unsafe { gui.request_resize.unwrap()(&host, 320, 200) });
        assert_eq!(*rec.resized.lock().unwrap(), Some((320, 200)));
        // SAFETY: as above.
        assert!(unsafe { gui.request_show.unwrap()(&host) });
        // SAFETY: as above.
        assert!(unsafe { gui.request_hide.unwrap()(&host) });
        // SAFETY: as above.
        unsafe { gui.closed.unwrap()(&host, true) };
        assert_eq!(*rec.closed.lock().unwrap(), Some(true));
    }

    #[test]
    fn gui_callbacks_decline_without_sink() {
        let data = HostData::new();
        let host = host_with(&data as *const HostData as *mut _);
        let gui = &HOST_GUI;
        // SAFETY: `host` points at the live `HostData` above.
        assert!(!unsafe { gui.request_resize.unwrap()(&host, 320, 200) });
        // SAFETY: as above.
        assert!(!unsafe { gui.request_show.unwrap()(&host) });
        // SAFETY: as above.
        assert!(!unsafe { gui.request_hide.unwrap()(&host) });
        // SAFETY: as above; `closed` is a no-op without a sink.
        unsafe { gui.closed.unwrap()(&host, false) };
    }
}
