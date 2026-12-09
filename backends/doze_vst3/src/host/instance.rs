//! A loaded, initialized and activated VST3 plugin instance.

use std::{
    ffi::c_void,
    ptr::null_mut,
    sync::{Arc, OnceLock},
};

use vst3::Steinberg::{IPluginBaseTrait, IPluginFactoryTrait, kResultOk};
use vst3::Steinberg::Vst::{
    IAudioProcessor, IAudioProcessorTrait, IComponent, IComponentHandler, IComponentTrait,
    IComponent_iid, IConnectionPoint, IConnectionPointTrait, IEditController,
    IEditControllerTrait, IEditController_iid, ProcessModes_, ProcessSetup, SpeakerArr,
    SymbolicSampleSizes_,
};
use vst3::{ComPtr, ComWrapper};

use doze_host::{GuiHost, HostError};

use super::{
    gui::Vst3Gui, handler::HostComponentHandler, library::Vst3Library, params::Vst3Params,
    state::Vst3State,
};

/// A loaded, activated VST3 plugin instance.
pub struct Vst3Instance {
    pub(crate) library: Arc<Vst3Library>,
    pub(crate) component: ComPtr<IComponent>,
    pub(crate) audio: ComPtr<IAudioProcessor>,
    pub(crate) controller: ComPtr<IEditController>,
    pub(crate) channels: usize,
    gui_host: OnceLock<Arc<dyn GuiHost>>,
    // Kept alive for the controller's lifetime.
    _handler: ComWrapper<HostComponentHandler>,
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

        // Create the edit controller and connect it to the component so they
        // share one parameter/state model.
        let mut controller_ptr: *mut c_void = null_mut();
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let result = unsafe {
            factory.createInstance(library.controller_cid(), IEditController_iid.as_ptr(), &mut controller_ptr)
        };
        if result != kResultOk || controller_ptr.is_null() {
            // SAFETY: `component` is live.
            unsafe { component.terminate() };
            return Err(HostError::NoPlugin);
        }
        let controller =
            // SAFETY: the pointer is a live COM object owned by this value.
            unsafe { ComPtr::<IEditController>::from_raw(controller_ptr as *mut IEditController) }
                .ok_or(HostError::NoPlugin)?;
        if unsafe { controller.initialize(null_mut()) } != kResultOk {
            // SAFETY: `component` is live.
            unsafe { component.terminate() };
            return Err(HostError::Init);
        }

        let handler = ComWrapper::new(HostComponentHandler::new(controller.clone()));
        let handler_ptr = handler
            .to_com_ptr::<IComponentHandler>()
            .ok_or(HostError::Init)?;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { controller.setComponentHandler(handler_ptr.as_ptr()) } != kResultOk {
            // SAFETY: both are live and initialized.
            unsafe {
                controller.terminate();
                component.terminate();
            }
            return Err(HostError::Init);
        }

        // Connect component <-> controller through `IConnectionPoint`.
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe {
            if let (Some(component_cp), Some(controller_cp)) = (
                component.cast::<IConnectionPoint>(),
                controller.cast::<IConnectionPoint>(),
            ) {
                component_cp.connect(controller_cp.as_ptr());
                controller_cp.connect(component_cp.as_ptr());
            }
        }

        let activation = (|| -> Result<(), HostError> {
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
            Ok(())
        })();
        if let Err(error) = activation {
            // SAFETY: both are live and initialized; reverse the connection and
            // handshake before releasing them.
            unsafe {
                if let (Some(component_cp), Some(controller_cp)) = (
                    component.cast::<IConnectionPoint>(),
                    controller.cast::<IConnectionPoint>(),
                ) {
                    component_cp.disconnect(controller_cp.as_ptr());
                    controller_cp.disconnect(component_cp.as_ptr());
                }
                controller.setComponentHandler(null_mut());
                controller.terminate();
                component.terminate();
            }
            return Err(error);
        }

        Ok(Self {
            library,
            component,
            audio,
            controller,
            channels,
            gui_host: OnceLock::new(),
            _handler: handler,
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

    /// The plugin's parameters, if the controller exposes any.
    pub fn params(&self) -> Option<Vst3Params> {
        let count = unsafe { self.controller.getParameterCount() };
        (count > 0).then(|| Vst3Params::new(self.controller.clone()))
    }

    /// The plugin's serializable state.
    pub fn state(&self) -> Option<Vst3State> {
        Some(Vst3State::new(self.component.clone(), self.controller.clone()))
    }

    /// The plugin's GUI, if the controller exposes a view.
    pub fn gui(&self) -> Option<Vst3Gui> {
        Vst3Gui::create(
            self.library.clone(),
            self.controller.clone(),
            self.gui_host.get().cloned(),
        )
    }
}

impl Drop for Vst3Instance {
    fn drop(&mut self) {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe {
            // Disconnect component <-> controller before terminating either.
            if let (Some(component_cp), Some(controller_cp)) = (
                self.component.cast::<IConnectionPoint>(),
                self.controller.cast::<IConnectionPoint>(),
            ) {
                component_cp.disconnect(controller_cp.as_ptr());
                controller_cp.disconnect(component_cp.as_ptr());
            }
            self.audio.setProcessing(0);
            self.component.setActive(0);
            self.controller.setComponentHandler(null_mut());
            self.controller.terminate();
            self.component.terminate();
        }
        // `library` (Arc) is dropped after this, running ModuleExit only when last.
    }
}
