//! A loaded VST3 module: one `GetPluginFactory` plus the component/controller
//! class ids it advertises. Kept alive by the instances it creates; `ModuleExit`
//! runs once, when the last instance is dropped.
//!
//! This module is the inbound FFI boundary: it opens the shared library and
//! calls the factory, so `unsafe` is allowed here.

#![allow(unsafe_code)]

use std::{
    ffi::c_void,
    path::Path,
    ptr::null_mut,
    sync::Arc,
};

use vst3::Steinberg::{
    FIDString, IPluginFactory, IPluginFactoryTrait, PClassInfo, PFactoryInfo, TUID, char8, kResultOk,
};
use vst3::ComPtr;

use doze_host::{HostError, PluginDescriptor};

use super::instance::Vst3Instance;

type ModuleEntryFn = unsafe extern "system" fn(*mut c_void) -> bool;
type ModuleExitFn = unsafe extern "system" fn();
type GetFactoryFn = unsafe extern "system" fn() -> *mut IPluginFactory;

/// A loaded VST3 module.
pub struct Vst3Library {
    factory: ComPtr<IPluginFactory>,
    component_cid: TUID,
    controller_cid: TUID,
    module_exit: ModuleExitFn,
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
    /// Open `path`, call `ModuleEntry`, and discover the first component and
    /// controller class ids.
    ///
    /// `path` may be a `.vst3` file or a bundle directory; bundles are resolved
    /// to their inner library first.
    pub fn load(path: &Path) -> Result<Arc<Self>, HostError> {
        let binary = doze_host::discovery::resolve_binary(path)
            .ok_or_else(|| HostError::Load(format!("no library in {}", path.display())))?;
        let path = binary.as_path();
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

        let mut component_cid = None;
        let mut controller_cid = None;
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
                "Audio Module Class" => {
                    component_cid.get_or_insert(info.cid);
                }
                "Component Controller Class" => {
                    controller_cid.get_or_insert(info.cid);
                }
                _ => {}
            }
        }

        Ok(Arc::new(Self {
            factory,
            component_cid: component_cid.ok_or(HostError::Unsupported)?,
            controller_cid: controller_cid.ok_or(HostError::Unsupported)?,
            module_exit,
            _library: library,
        }))
    }

    /// Create, initialize and activate one plugin instance.
    pub fn instantiate(
        self: &Arc<Self>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
    ) -> Result<Vst3Instance, HostError> {
        Vst3Instance::create(self.clone(), sample_rate, channels, frames)
    }

    pub(crate) fn component_cid(&self) -> FIDString {
        self.component_cid.as_ptr()
    }

    pub(crate) fn controller_cid(&self) -> FIDString {
        self.controller_cid.as_ptr()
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
