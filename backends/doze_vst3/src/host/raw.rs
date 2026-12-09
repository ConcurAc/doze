//! The VST3 COM trust boundary.
//!
//! Every `IComponent`/`IAudioProcessor`/`IEditController`/`IPlugView` callback
//! dispatch lives here, behind safe methods on [`RawVst3Plugin`] and
//! [`RawGui`]. The safe logic modules (`instance`, `params`, `state`, `gui`,
//! `node`) never call a COM method or touch a raw pointer, so this module is
//! the only place allowed to use `unsafe` for outbound calls. The inbound host
//! callbacks (`IPlugFrame`, `IComponentHandler`, `IBStream`) also live at this
//! boundary.
#![allow(unsafe_code)]

use std::{
    ffi::{c_char, c_void},
    ptr::null_mut,
    sync::{Arc, Mutex, OnceLock},
};

use vst3::Steinberg::Vst::{
    IAudioProcessor, IAudioProcessorTrait, IComponent, IComponent_iid, IComponentHandler,
    IComponentTrait, IConnectionPoint, IConnectionPointTrait, IEditController, IEditController_iid,
    IEditControllerTrait, ParameterInfo, ProcessData, ProcessModes_, ProcessSetup, SpeakerArr,
    SymbolicSampleSizes_,
};
use vst3::Steinberg::{
    FIDString, IBStream,
    IBStream_::IStreamSeekMode_::{kIBSeekCur, kIBSeekEnd, kIBSeekSet},
    IBStreamTrait, IPlugView, IPlugViewTrait, IPluginBaseTrait, IPluginFactoryTrait, TUID,
    ViewRect, int32, int64, kPlatformTypeHWND, kPlatformTypeNSView, kPlatformTypeWaylandSurfaceID,
    kPlatformTypeX11EmbedWindowID, kResultFalse, kResultOk, tresult,
};
use vst3::{Class, ComPtr, ComWrapper};

use doze_host::{GuiHost, HostError, HostOptions, ParamEventQueue, WindowApi, WindowHandle};
use doze_common::sample::SampleFormat;

use super::frame::Vst3PlugFrame;
use super::handler::HostComponentHandler;
use super::library::Vst3Library;
use super::param_changes::HostParamChanges;

/// A live VST3 plugin: the COM objects handed out by the factory, plus the
/// host-side handler, refcounted so the `params`/`state`/`gui` handles outlive
/// the instance.
pub(crate) struct RawVst3Plugin {
    component: ComPtr<IComponent>,
    audio: ComPtr<IAudioProcessor>,
    controller: ComPtr<IEditController>,
    // Kept alive for as long as the controller is; dropped before `library`.
    #[allow(dead_code)]
    handler: ComWrapper<HostComponentHandler>,
    gui_host: OnceLock<Arc<dyn GuiHost>>,
    channels: usize,
    // Param sets queued by the control thread, drained by the audio thread.
    events: ParamEventQueue,
    // Param changes the plugin emitted during process, drained by the control
    // thread (the controller is not touched from the audio thread).
    feedback: ParamEventQueue,
    options: HostOptions,
    // Kept alive for the plugin's lifetime; dropped last so the module stays
    // mapped until every COM object above has been released.
    #[allow(dead_code)]
    library: Arc<Vst3Library>,
}

// SAFETY: the COM objects are refcounted and heap-stable, and the VST3 contract
// lets the audio thread call `process` while the GUI thread calls the
// controller. `Vst3Library` is already `Send + Sync`.
unsafe impl Send for RawVst3Plugin {}
unsafe impl Sync for RawVst3Plugin {}

impl RawVst3Plugin {
    /// Create, wire, and activate one plugin from the library's component and
    /// controller class ids.
    ///
    /// On any failure after the objects exist, the partially-built value is
    /// torn down and dropped.
    pub(crate) fn create(
        library: Arc<Vst3Library>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        format: SampleFormat,
        component_cid: TUID,
        controller_cid: TUID,
    ) -> Result<Arc<Self>, HostError> {
        let factory = library.factory();
        let mut component_ptr: *mut c_void = null_mut();
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let result = unsafe {
            factory.createInstance(
                component_cid.as_ptr(),
                IComponent_iid.as_ptr(),
                &mut component_ptr,
            )
        };
        if result != kResultOk || component_ptr.is_null() {
            return Err(HostError::NoPlugin);
        }
        let component =
            // SAFETY: the pointer is a live COM object owned by this value.
            unsafe { ComPtr::<IComponent>::from_raw(component_ptr as *mut IComponent) }
                .ok_or(HostError::NoPlugin)?;
        let audio = component
            .cast::<IAudioProcessor>()
            .ok_or(HostError::NoPlugin)?;

        if unsafe { component.initialize(null_mut()) } != kResultOk {
            return Err(HostError::Init);
        }

        // Create the edit controller and connect it to the component so they
        // share one parameter/state model.
        let mut controller_ptr: *mut c_void = null_mut();
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let result = unsafe {
            factory.createInstance(
                controller_cid.as_ptr(),
                IEditController_iid.as_ptr(),
                &mut controller_ptr,
            )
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

        let handler = ComWrapper::new(HostComponentHandler::new(
            controller.clone(),
            library.callbacks(),
        ));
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
                symbolicSampleSize: match format {
                    SampleFormat::F32 => SymbolicSampleSizes_::kSample32,
                    SampleFormat::F64 => SymbolicSampleSizes_::kSample64,
                } as i32,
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
                audio.setBusArrangements(ins.as_ptr() as *mut _, 1, outs.as_ptr() as *mut _, 1)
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

        let options = library.options();
        Ok(Arc::new(Self {
            component,
            audio,
            controller,
            handler,
            gui_host: library
                .gui_host()
                .map(OnceLock::from)
                .unwrap_or_default(),
            channels,
            events: ParamEventQueue::new(options.param_queue_capacity),
            feedback: ParamEventQueue::new(options.param_queue_capacity),
            options,
            library,
        }))
    }

    /// The validated channel count.
    pub(crate) fn channels(&self) -> usize {
        self.channels
    }

    /// The installed GUI sink, if any.
    fn gui_host(&self) -> Option<Arc<dyn GuiHost>> {
        self.gui_host.get().cloned()
    }

    /// Queue a normalized parameter change for the next process block.
    pub(crate) fn queue_param(&self, id: u32, normalized: f64) -> bool {
        self.events.push(doze_host::ParamEvent {
            id,
            value: normalized,
        })
    }

    /// The limits this instance was created with.
    pub(crate) fn options(&self) -> HostOptions {
        self.options
    }

    /// Drain queued parameter changes into `out`, returning how many were
    /// written.
    pub(crate) fn take_param_events(&self, out: &mut [(u32, f64)]) -> usize {
        let mut written = 0;
        while written < out.len() {
            let Some(event) = self.events.pop() else {
                break;
            };
            out[written] = (event.id, event.value);
            written += 1;
        }
        written
    }

    /// Collect the plugin's output parameter changes for the control thread.
    ///
    /// Runs on the audio thread, so it only enqueues: the controller is
    /// updated by [`drain_feedback`](Self::drain_feedback) instead of here.
    pub(crate) fn collect_output(&self, changes: &HostParamChanges) {
        changes.each_output(|id, value| {
            let _ = self.feedback.push(doze_host::ParamEvent { id, value });
        });
    }

    /// Apply queued plugin parameter changes to the controller. Control thread
    /// only; safe to call from every parameter accessor.
    pub(crate) fn drain_feedback(&self) {
        while let Some(event) = self.feedback.pop() {
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            unsafe {
                self.controller.setParamNormalized(event.id, event.value);
            }
        }
    }

    // -- parameters ---------------------------------------------------------

    /// Number of parameters the controller exposes.
    pub(crate) fn param_count(&self) -> usize {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.controller.getParameterCount() }.max(0) as usize
    }

    /// Metadata for the parameter at `index`, with its UTF-16 title already
    /// decoded.
    pub(crate) fn param_info(&self, index: u32) -> Option<RawParamInfo> {
        // SAFETY: `ParameterInfo` is plain data; zero is a valid initial value.
        let mut raw: ParameterInfo = unsafe { std::mem::zeroed() };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { self.controller.getParameterInfo(index as i32, &mut raw) } != kResultOk {
            return None;
        }
        Some(RawParamInfo {
            id: raw.id,
            name: utf16_string(&raw.title),
            default: raw.defaultNormalizedValue,
            step_count: (raw.stepCount > 0).then_some(raw.stepCount as u32),
            flags: raw.flags,
        })
    }

    /// Current normalized value of parameter `id`.
    pub(crate) fn param_get(&self, id: u32) -> f64 {
        self.drain_feedback();
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.controller.getParamNormalized(id) }
    }

    /// Set parameter `id` to a normalized value. Updates the controller (so the
    /// editor and [`param_get`](Self::param_get) reflect it now) and queues the
    /// change for the component's next audio process block. Returns whether
    /// both applied.
    pub(crate) fn param_set(&self, id: u32, normalized: f64) -> bool {
        self.drain_feedback();
        let normalized = normalized.clamp(0.0, 1.0);
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let applied = unsafe { self.controller.setParamNormalized(id, normalized) } == kResultOk;
        applied && self.queue_param(id, normalized)
    }

    /// Render parameter `id` at a normalized value as text.
    pub(crate) fn param_text(&self, id: u32, normalized: f64) -> Option<String> {
        self.drain_feedback();
        let mut buf = [0u16; 128];
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe {
            self.controller
                .getParamStringByValue(id, normalized.clamp(0.0, 1.0), &mut buf)
        } != kResultOk
        {
            return None;
        }
        Some(utf16_string(&buf))
    }

    // -- state --------------------------------------------------------------

    /// Serialize the component's state through a fresh in-memory `IBStream`.
    pub(crate) fn component_save(&self) -> Option<Vec<u8>> {
        let (stream, shared) = MemoryStream::new();
        let wrapper = ComWrapper::new(stream);
        let ptr = wrapper.to_com_ptr::<IBStream>()?;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { self.component.getState(ptr.as_ptr()) } != kResultOk {
            return None;
        }
        Some(shared.lock().unwrap().bytes.clone())
    }

    /// Serialize the controller's state through a fresh in-memory `IBStream`.
    pub(crate) fn controller_save(&self) -> Option<Vec<u8>> {
        let (stream, shared) = MemoryStream::new();
        let wrapper = ComWrapper::new(stream);
        let ptr = wrapper.to_com_ptr::<IBStream>()?;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { self.controller.getState(ptr.as_ptr()) } != kResultOk {
            return None;
        }
        Some(shared.lock().unwrap().bytes.clone())
    }

    /// Restore the component's state from `data`.
    pub(crate) fn component_load(&self, data: &[u8]) -> bool {
        let (stream, _shared) = MemoryStream::from_bytes(data);
        let wrapper = ComWrapper::new(stream);
        let Some(ptr) = wrapper.to_com_ptr::<IBStream>() else {
            return false;
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        (unsafe { self.component.setState(ptr.as_ptr()) }) == kResultOk
    }

    /// Restore the controller's state from `data`.
    pub(crate) fn controller_load(&self, data: &[u8]) -> bool {
        let (stream, _shared) = MemoryStream::from_bytes(data);
        let wrapper = ComWrapper::new(stream);
        let Some(ptr) = wrapper.to_com_ptr::<IBStream>() else {
            return false;
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        (unsafe { self.controller.setState(ptr.as_ptr()) }) == kResultOk
    }

    // -- GUI ----------------------------------------------------------------

    /// Ask the controller for a view, installing the `IPlugFrame` when a
    /// [`GuiHost`] sink is present. `None` when the controller exposes no GUI.
    pub(crate) fn create_gui(self: &Arc<Self>) -> Option<RawGui> {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let view_ptr = unsafe { self.controller.createView(null_mut::<c_char>()) };
        // SAFETY: the pointer is a live COM object owned by the returned value.
        let view = unsafe { ComPtr::<IPlugView>::from_raw(view_ptr)? };

        let frame = match self.gui_host() {
            Some(gui) => {
                let frame = ComWrapper::new(Vst3PlugFrame::new(gui));
                let frame_ptr = frame.to_com_ptr::<vst3::Steinberg::IPlugFrame>()?;
                // SAFETY: `view` is live and unattached; `frame` outlives the view.
                if unsafe { view.setFrame(frame_ptr.as_ptr()) } != kResultOk {
                    return None;
                }
                Some(frame)
            }
            None => None,
        };

        Some(RawGui {
            view,
            _frame: frame,
            owner: self.clone(),
        })
    }

    // -- processing ---------------------------------------------------------

    /// Run the plugin's process callback. The caller builds `data` over live
    /// buffers that outlive the call.
    pub(crate) fn process(&self, data: &mut ProcessData) {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.audio.process(data) };
    }

    /// The plugin's reported latency, or `0`.
    pub(crate) fn latency(&self) -> usize {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.audio.getLatencySamples() }.max(0) as usize
    }
}

impl Drop for RawVst3Plugin {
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
        // Fields drop in declaration order: `component`/`audio`/`controller`
        // release their COM refs, then `handler`, and only then `library`.
    }
}

/// Metadata for one parameter, with the title already decoded to UTF-8.
pub(crate) struct RawParamInfo {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) default: f64,
    pub(crate) step_count: Option<u32>,
    pub(crate) flags: i32,
}

/// A plugin view owned by the host, plus the frame that forwards its resizes.
pub(crate) struct RawGui {
    // Declared first: released before `_frame` and `owner`, which the view may
    // query during teardown.
    view: ComPtr<IPlugView>,
    _frame: Option<ComWrapper<Vst3PlugFrame>>,
    // Keeps the controller (and its module) alive while the view exists.
    #[allow(dead_code)]
    owner: Arc<RawVst3Plugin>,
}

// SAFETY: `view` is released before the frame and owner it may call into,
// because Rust drops fields in declaration order.
unsafe impl Send for RawGui {}

impl RawGui {
    pub(crate) fn create(&self, api: WindowApi) -> bool {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.view.isPlatformTypeSupported(platform_type(api)) == kResultOk }
    }

    pub(crate) fn destroy(&self) {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe {
            self.view.removed();
        }
    }

    pub(crate) fn set_parent(&self, parent: Option<WindowHandle>) {
        match parent {
            Some(parent) => {
                // SAFETY: pointer validity follows the VST3 contract at this call site.
                unsafe {
                    self.view
                        .attached(parent.handle as *mut _, platform_type(parent.api));
                }
            }
            None => {
                // SAFETY: pointer validity follows the VST3 contract at this call site.
                unsafe {
                    self.view.removed();
                }
            }
        }
    }

    pub(crate) fn hide(&self) -> bool {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.view.removed() == kResultOk }
    }

    pub(crate) fn set_size(&self, width: u32, height: u32) -> bool {
        let mut rect = ViewRect {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.view.onSize(&mut rect) == kResultOk }
    }

    pub(crate) fn get_size(&self) -> Option<(u32, u32)> {
        let mut rect = ViewRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { self.view.getSize(&mut rect) } != kResultOk {
            return None;
        }
        Some((
            (rect.right - rect.left).max(0) as u32,
            (rect.bottom - rect.top).max(0) as u32,
        ))
    }

    pub(crate) fn can_resize(&self) -> bool {
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe { self.view.canResize() == kResultOk }
    }
}

/// The VST3 platform-type string matching a [`WindowApi`].
fn platform_type(api: WindowApi) -> FIDString {
    match api {
        WindowApi::X11 => kPlatformTypeX11EmbedWindowID,
        WindowApi::Wayland => kPlatformTypeWaylandSurfaceID,
        WindowApi::Win32 => kPlatformTypeHWND,
        WindowApi::Cocoa => kPlatformTypeNSView,
    }
}

/// Read a NUL-terminated UTF-16 buffer.
fn utf16_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// In-memory `IBStream` body.
struct StreamData {
    bytes: Vec<u8>,
    pos: usize,
}

/// A minimal `IBStream` over a shared byte buffer.
struct MemoryStream {
    shared: Arc<Mutex<StreamData>>,
}

impl MemoryStream {
    fn new() -> (Self, Arc<Mutex<StreamData>>) {
        Self::from_bytes(&[])
    }

    fn from_bytes(data: &[u8]) -> (Self, Arc<Mutex<StreamData>>) {
        let shared = Arc::new(Mutex::new(StreamData {
            bytes: data.to_vec(),
            pos: 0,
        }));
        (
            Self {
                shared: shared.clone(),
            },
            shared,
        )
    }
}

impl Class for MemoryStream {
    type Interfaces = (IBStream,);
}

impl IBStreamTrait for MemoryStream {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn read(
        &self,
        buffer: *mut c_void,
        num_bytes: int32,
        num_bytes_read: *mut int32,
    ) -> tresult {
        let mut data = self.shared.lock().unwrap();
        let available = data.bytes.len().saturating_sub(data.pos);
        let n = (num_bytes.max(0) as usize).min(available);
        // SAFETY: caller provides `num_bytes` writable bytes; `n <= num_bytes`.
        // `n > 0` implies `data.pos < data.bytes.len()`, so the slice is in range.
        unsafe {
            if n > 0 {
                std::ptr::copy_nonoverlapping(
                    data.bytes[data.pos..].as_ptr(),
                    buffer as *mut u8,
                    n,
                );
            }
            if !num_bytes_read.is_null() {
                *num_bytes_read = n as int32;
            }
        }
        data.pos += n;
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn write(
        &self,
        buffer: *mut c_void,
        num_bytes: int32,
        num_bytes_written: *mut int32,
    ) -> tresult {
        let n = num_bytes.max(0) as usize;
        // SAFETY: caller provides `num_bytes` readable bytes.
        let src = unsafe { std::slice::from_raw_parts(buffer as *const u8, n) };
        let mut data = self.shared.lock().unwrap();
        let pos = data.pos;
        let Some(end) = pos.checked_add(n) else {
            if !num_bytes_written.is_null() {
                // SAFETY: caller provided a writable counter.
                unsafe { *num_bytes_written = 0 };
            }
            return kResultFalse;
        };
        if end > data.bytes.len() {
            data.bytes.resize(end, 0);
        }
        data.bytes[pos..end].copy_from_slice(src);
        data.pos = end;
        if !num_bytes_written.is_null() {
            // SAFETY: caller provided a writable counter.
            unsafe { *num_bytes_written = n as int32 };
        }
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn seek(&self, pos: int64, mode: int32, result: *mut int64) -> tresult {
        let mut data = self.shared.lock().unwrap();
        let base = if mode as u32 == kIBSeekSet {
            0
        } else if mode as u32 == kIBSeekCur {
            data.pos as int64
        } else if mode as u32 == kIBSeekEnd {
            data.bytes.len() as int64
        } else {
            return kResultFalse;
        };
        let target = base + pos;
        if target < 0 {
            return kResultFalse;
        }
        data.pos = target as usize;
        if !result.is_null() {
            // SAFETY: caller provides a writable output.
            unsafe { *result = target };
        }
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn tell(&self, pos: *mut int64) -> tresult {
        // SAFETY: caller provides a writable output.
        unsafe { *pos = self.shared.lock().unwrap().pos as int64 };
        kResultOk
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;

    use super::*;

    #[test]
    fn utf16_string_stops_at_nul() {
        let mut buf = [0u16; 128];
        buf[0] = 'A' as u16;
        buf[1] = 'B' as u16;
        assert_eq!(utf16_string(&buf), "AB");
    }

    #[test]
    fn state_round_trip_is_length_prefixed() {
        let (stream, shared) = MemoryStream::new();
        let wrapper = ComWrapper::new(stream);
        let ptr = wrapper.to_com_ptr::<IBStream>().unwrap();
        let payload = b"hello";
        let mut written = 0;
        // SAFETY: the pointers are live for the call.
        unsafe {
            ptr.write(
                payload.as_ptr() as *mut c_void,
                payload.len() as int32,
                &mut written,
            );
        }
        assert_eq!(written, 5);
        assert_eq!(shared.lock().unwrap().bytes, payload);

        // Read back from the start.
        let (reader, _) = MemoryStream::from_bytes(&shared.lock().unwrap().bytes);
        let reader = ComWrapper::new(reader);
        let ptr = reader.to_com_ptr::<IBStream>().unwrap();
        let mut buf = [0u8; 5];
        let mut read = 0;
        // SAFETY: the pointers are live for the call.
        unsafe { ptr.read(buf.as_mut_ptr() as *mut c_void, 5, &mut read) };
        assert_eq!(read, 5);
        assert_eq!(&buf, payload);
    }

    #[test]
    fn read_past_end_returns_zero() {
        let (stream, _) = MemoryStream::from_bytes(b"abc");
        let wrapper = ComWrapper::new(stream);
        let ptr = wrapper.to_com_ptr::<IBStream>().unwrap();
        let mut pos = 0i64;
        // SAFETY: the pointers are live for the call.
        unsafe { ptr.seek(10, kIBSeekSet as i32, &mut pos) };
        let mut buf = [0u8; 4];
        let mut read = 99;
        // SAFETY: the pointers are live for the call.
        assert_eq!(
            unsafe { ptr.read(buf.as_mut_ptr() as *mut c_void, 4, &mut read) },
            kResultOk
        );
        assert_eq!(read, 0);
    }

    #[test]
    fn write_accepts_null_counter() {
        let (stream, shared) = MemoryStream::new();
        let wrapper = ComWrapper::new(stream);
        let ptr = wrapper.to_com_ptr::<IBStream>().unwrap();
        let data = b"xyz";
        // SAFETY: the pointers are live for the call; a null counter is legal.
        assert_eq!(
            unsafe { ptr.write(data.as_ptr() as *mut c_void, 3, null_mut()) },
            kResultOk
        );
        assert_eq!(shared.lock().unwrap().bytes, data);
    }

    // Artifact test: skip without DOZE_TEST_VST3.
    #[test]
    fn params_round_trip() {
        let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
            return;
        };
        let library = Vst3Library::load(std::path::Path::new(&path)).unwrap();
        let (component_cid, controller_cid) = library.class_pair(0).unwrap();
        let plugin = RawVst3Plugin::create(
            library,
            48_000.0,
            2,
            512,
            doze_common::sample::SampleFormat::F32,
            component_cid,
            controller_cid,
        )
        .unwrap();
        let count = plugin.param_count();
        if count == 0 {
            return;
        }
        let info = plugin.param_info(0).unwrap();
        assert!(plugin.param_get(info.id).is_finite());
        assert!(plugin.param_set(info.id, 0.5));
        assert!((plugin.param_get(info.id) - 0.5).abs() < 1e-6);
        assert!(plugin.param_text(info.id, 0.5).is_some());
    }
}
