//! A loaded, initialized and activated VST3 plugin instance.

use std::{
    ffi::c_void,
    ptr::null_mut,
    sync::{Arc, OnceLock},
};

use vst3::Steinberg::{IPluginBaseTrait, IPluginFactoryTrait, kResultOk};
use vst3::Steinberg::Vst::{
    IAudioProcessor, IAudioProcessorTrait, IComponent, IComponentTrait, IComponent_iid,
    ProcessSetup, ProcessModes_, SpeakerArr, SymbolicSampleSizes_,
};
use vst3::ComPtr;

use doze_host::{GuiHost, HostError};

use super::{gui::Vst3Gui, library::Vst3Library};

/// A loaded, activated VST3 plugin instance.
pub struct Vst3Instance {
    pub(crate) library: Arc<Vst3Library>,
    pub(crate) component: ComPtr<IComponent>,
    pub(crate) audio: ComPtr<IAudioProcessor>,
    pub(crate) channels: usize,
    gui_host: OnceLock<Arc<dyn GuiHost>>,
}

unsafe impl Send for Vst3Instance {}

impl Vst3Instance {
    pub(crate) fn create(
        library: Arc<Vst3Library>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
    ) -> Result<Self, HostError> {
        if channels == 0 || frames == 0 {
            return Err(HostError::Load("channels and frames must be > 0".into()));
        }

        let factory = library.factory();
        let mut component_ptr: *mut c_void = null_mut();
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let result = unsafe {
            factory.createInstance(library.component_cid(), IComponent_iid.as_ptr(), &mut component_ptr)
        };
        if result != kResultOk || component_ptr.is_null() {
            return Err(HostError::NoPlugin);
        }
        let component =
            // SAFETY: the pointer is a live COM object owned by this value.
            unsafe { ComPtr::<IComponent>::from_raw(component_ptr as *mut IComponent) }
                .ok_or(HostError::NoPlugin)?;
        let audio = component.cast::<IAudioProcessor>().ok_or(HostError::NoPlugin)?;

        if unsafe { component.initialize(null_mut()) } != kResultOk {
            return Err(HostError::Init);
        }

        let mut setup = ProcessSetup {
            processMode: ProcessModes_::kRealtime as i32,
            symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
            maxSamplesPerBlock: frames as i32,
            sampleRate: sample_rate,
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { audio.setupProcessing(&mut setup) } != kResultOk {
            return Err(HostError::Activate);
        }

        // Stereo bus arrangement (or mono when `channels == 1`).
        let arrangement = if channels == 1 {
            SpeakerArr::kMono
        } else {
            SpeakerArr::kStereo
        };
        let ins = [arrangement];
        let outs = [arrangement];
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe {
            audio.setBusArrangements(
                ins.as_ptr() as *mut _,
                1,
                outs.as_ptr() as *mut _,
                1,
            )
        } != kResultOk
        {
            return Err(HostError::Channels {
                expected: channels,
                got: if channels == 1 { 1 } else { 2 },
            });
        }

        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { component.setActive(1) } != kResultOk {
            return Err(HostError::Activate);
        }
        if unsafe { audio.setProcessing(1) } != kResultOk {
            return Err(HostError::Activate);
        }

        Ok(Self {
            library,
            component,
            audio,
            channels,
            gui_host: OnceLock::new(),
        })
    }

    /// The instance's validated channel count.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Install the sink that receives this instance's GUI resize requests.
    ///
    /// Call once, before [`gui`](Self::gui). Later calls are ignored.
    pub fn set_gui_host(&self, host: Arc<dyn GuiHost>) {
        let _ = self.gui_host.set(host);
    }

    /// The plugin's GUI, if the controller exposes a view.
    pub fn gui(&self) -> Option<Vst3Gui> {
        Vst3Gui::create(self.library.clone(), self.gui_host.get().cloned())
    }
}

impl Drop for Vst3Instance {
    fn drop(&mut self) {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe {
            self.audio.setProcessing(0);
            self.component.setActive(0);
            self.component.terminate();
        }
        // `library` (Arc) is dropped after this, running ModuleExit only when last.
    }
}
