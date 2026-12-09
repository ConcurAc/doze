//! A loaded VST3 module: one `GetPluginFactory` plus the component/controller
//! class ids it advertises. Kept alive by the instances it creates; `ModuleExit`
//! runs once, when the last instance is dropped.
//!
//! This module is the inbound FFI boundary: it opens the shared library and
//! calls the factory, so `unsafe` is allowed here.

#![allow(unsafe_code)]

use std::{
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::{Arc, Mutex, OnceLock, Weak},
};

use vst3::Steinberg::{
    FIDString, IPluginFactory, IPluginFactoryTrait, PClassInfo, PFactoryInfo, TUID, char8, kResultOk,
};
use vst3::ComPtr;

use doze_common::sample::SampleFormat;
use doze_host::{GuiHost, HostCallbacks, HostError, HostOptions, PluginDescriptor};

use super::instance::Vst3Instance;

type ModuleEntryFn = unsafe extern "system" fn(*mut c_void) -> bool;
type ModuleExitFn = unsafe extern "system" fn();
type GetFactoryFn = unsafe extern "system" fn() -> *mut IPluginFactory;

/// A loaded VST3 module.
pub struct Vst3Library {
    factory: ComPtr<IPluginFactory>,
    // (component class id, controller class id) pairs, in discovery order.
    classes: Vec<(TUID, TUID)>,
    module_exit: ModuleExitFn,
    // Host sinks installed once, before instances are created.
    gui_host: OnceLock<Arc<dyn GuiHost>>,
    callbacks: OnceLock<Arc<dyn HostCallbacks>>,
    options: OnceLock<HostOptions>,
    // Kept last: dropped (unloaded) after everything that depends on it.
    _library: libloading::Library,
}

// The module is initialised once and never mutated afterwards.
unsafe impl Send for Vst3Library {}
unsafe impl Sync for Vst3Library {}

impl Drop for Vst3Library {
    fn drop(&mut self) {
        // SAFETY: the function pointer was loaded from the live module.
        unsafe { (self.module_exit)() };
    }
}

/// Reads a fixed-size `char8` buffer as a NUL-terminated string.
fn fixed_string(buf: &[char8]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let bytes = buf[..len].iter().map(|&c| c as u8).collect::<Vec<_>>();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Call `f` with each class the factory advertises.
fn each_class(factory: &ComPtr<IPluginFactory>, mut f: impl FnMut(&PClassInfo)) {
    // SAFETY: pointer validity follows the VST3 contract at this call site.
    let count = unsafe { factory.countClasses() };
    for index in 0..count.max(0) {
        let mut info = PClassInfo {
            cid: [0; 16],
            cardinality: 0,
            category: [0; 32],
            name: [0; 64],
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { factory.getClassInfo(index, &mut info) } == kResultOk {
            f(&info);
        }
    }
}

/// Hex encoding of a class id, usable as a stable key.
fn hex_cid(cid: &TUID) -> String {
    cid.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Vst3Library {
    /// Open `path`, call `ModuleEntry`, and discover every component/controller
    /// class pair.
    ///
    /// `path` may be a `.vst3` file or a bundle directory; bundles are resolved
    /// to their inner binary first. Loads of the same module share one
    /// `Vst3Library` while any instance of it lives, so `ModuleEntry` runs once
    /// per module instead of once per load.
    pub fn load(path: &Path) -> Result<Arc<Self>, HostError> {
        static CACHE: OnceLock<Mutex<HashMap<PathBuf, Weak<Vst3Library>>>> = OnceLock::new();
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
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let library = unsafe { libloading::Library::new(path) }
            .map_err(|e| HostError::Load(e.to_string()))?;

        let entry: ModuleEntryFn = *unsafe { library.get(b"ModuleEntry\0") }
            .map_err(|_| HostError::Unsupported)?;
        if !unsafe { entry(null_mut()) } {
            return Err(HostError::Init);
        }
        // SAFETY: the function pointer was loaded from the live module.
        let get_factory: GetFactoryFn = *unsafe { library.get(b"GetPluginFactory\0") }
            .map_err(|_| HostError::Unsupported)?;
        let module_exit: ModuleExitFn = *unsafe { library.get(b"ModuleExit\0") }
            .map_err(|_| HostError::Unsupported)?;

        let factory = unsafe { ComPtr::<IPluginFactory>::from_raw(get_factory()) }
            .ok_or(HostError::Unsupported)?;

        let mut components = Vec::new();
        let mut controllers = Vec::new();
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let count = unsafe { factory.countClasses() };
        for index in 0..count.max(0) {
            let mut info = PClassInfo {
                cid: [0; 16],
                cardinality: 0,
                category: [0; 32],
                name: [0; 64],
            };
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            if unsafe { factory.getClassInfo(index, &mut info) } != kResultOk {
                continue;
            }
            match fixed_string(&info.category).as_str() {
                "Audio Module Class" => components.push(info.cid),
                "Component Controller Class" => controllers.push(info.cid),
                _ => {}
            }
        }

        // ponytail: component/controller pairing is positional. VST3 gives no
        // standard link field; single-class modules (the norm) are unaffected.
        // Match by name when a module needs unambiguous multi-class pairing.
        let classes = components
            .into_iter()
            .zip(controllers)
            .collect::<Vec<(TUID, TUID)>>();
        if classes.is_empty() {
            return Err(HostError::Unsupported);
        }

        Ok(Arc::new(Self {
            factory,
            classes,
            module_exit,
            gui_host: OnceLock::new(),
            callbacks: OnceLock::new(),
            options: OnceLock::new(),
            _library: library,
        }))
    }

    /// Install the GUI-request sink for every future instance. Later calls ignored.
    pub fn set_gui_host(&self, host: Arc<dyn GuiHost>) {
        let _ = self.gui_host.set(host);
    }

    /// Install the restart sink for every future instance. Later calls ignored.
    pub fn set_callbacks(&self, callbacks: Arc<dyn HostCallbacks>) {
        let _ = self.callbacks.set(callbacks);
    }

    pub(crate) fn gui_host(&self) -> Option<Arc<dyn GuiHost>> {
        self.gui_host.get().cloned()
    }

    pub(crate) fn callbacks(&self) -> Option<Arc<dyn HostCallbacks>> {
        self.callbacks.get().cloned()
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

    /// Create, initialize and activate the first class at `f32`.
    pub fn instantiate(
        self: &Arc<Self>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
    ) -> Result<Vst3Instance, HostError> {
        self.instantiate_class_with(SampleFormat::F32, sample_rate, channels, frames, 0)
    }

    /// Create, initialize and activate the class at `class` at `f32`.
    pub fn instantiate_class(
        self: &Arc<Self>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        class: usize,
    ) -> Result<Vst3Instance, HostError> {
        self.instantiate_class_with(SampleFormat::F32, sample_rate, channels, frames, class)
    }

    /// Create, initialize and activate a class at the given sample format.
    pub(crate) fn instantiate_class_with(
        self: &Arc<Self>,
        format: SampleFormat,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        class: usize,
    ) -> Result<Vst3Instance, HostError> {
        let (component_cid, controller_cid) = self.class_pair(class).ok_or(HostError::NoPlugin)?;
        Vst3Instance::create(
            self.clone(),
            sample_rate,
            channels,
            frames,
            format,
            component_cid,
            controller_cid,
        )
    }

    /// The class ids of the component/controller pair at `class`.
    pub(crate) fn class_pair(&self, class: usize) -> Option<(TUID, TUID)> {
        self.classes.get(class).copied()
    }

    #[allow(dead_code)]
    pub(crate) fn component_cid(&self) -> FIDString {
        self.classes[0].0.as_ptr()
    }

    #[allow(dead_code)]
    pub(crate) fn controller_cid(&self) -> FIDString {
        self.classes[0].1.as_ptr()
    }

    pub(crate) fn factory(&self) -> &ComPtr<IPluginFactory> {
        &self.factory
    }

    /// Metadata for every audio module class, without instantiating.
    ///
    /// ponytail: `version` stays empty; it lives in `PClassInfo2`/`3`, which
    /// this factory scan does not query. Add when a UI needs version strings.
    pub fn descriptors(&self) -> Vec<PluginDescriptor> {
        let mut factory_info = PFactoryInfo {
            vendor: [0; 64],
            url: [0; 256],
            email: [0; 128],
            flags: 0,
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let vendor = if unsafe { self.factory.getFactoryInfo(&mut factory_info) } == kResultOk {
            fixed_string(&factory_info.vendor)
        } else {
            String::new()
        };
        let mut out = Vec::new();
        each_class(&self.factory, |info| {
            if fixed_string(&info.category) == "Audio Module Class" {
                out.push(PluginDescriptor {
                    id: hex_cid(&info.cid),
                    name: fixed_string(&info.name),
                    vendor: vendor.clone(),
                    version: String::new(),
                    category: None,
                });
            }
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_string_reads_until_nul() {
        let mut buf = [0 as char8; 32];
        buf[0] = b'A' as char8;
        buf[1] = b'B' as char8;
        assert_eq!(fixed_string(&buf), "AB");
    }
}
