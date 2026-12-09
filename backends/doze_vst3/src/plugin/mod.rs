//! VST3 component object and the per-instance resources it shares with the
//! controller.

use std::cell::{Cell, UnsafeCell};
use std::ffi::c_void;

use doze_common::identifier::{IdentifierHash, StrongIdentifier};
use doze_plugin::{
    extensions::{
        Extension,
        audio_ports::{AudioPortDescriptor, AudioPortFlags, PortDirection, PortGroup},
        params::Param,
    },
    factory::plugin::PluginDefinition,
    plugin::{Entity, EntityRegistry, Plugin, PluginDescriptor},
};
use vst3::Interface;
use vst3::Steinberg::Vst::{
    BusDirection, BusDirections_, BusInfo, BusInfo_, BusTypes_, IAudioProcessor,
    IAudioProcessorTrait, IComponent, IComponentHandler, IComponentTrait,
    IProcessContextRequirements, IProcessContextRequirementsTrait, IoMode, MediaType, MediaTypes_,
    ProcessContext_, ProcessData, ProcessSetup, RestartFlags_, RoutingInfo, SpeakerArr,
    SpeakerArrangement, TChar,
};
use vst3::Steinberg::{
    FUnknown, IBStream, TUID, char8, int32, kInvalidArgument, kNotImplemented, kResultFalse,
    kResultOk, tresult, uint32,
};

use crate::{
    Vst3,
    extensions::{
        Vst3AudioPorts, Vst3Gui, Vst3Latency, Vst3NotePorts, Vst3Params, Vst3Payload, Vst3State,
    },
    process::Vst3AudioBus,
};

pub mod editor;
pub(crate) mod feature;
pub mod view;

pub use editor::Vst3Controller;

/// Stable VST3 parameter id, derived from the parameter's symbolic name.
pub type Vst3ParamId = IdentifierHash<u32>;

/// Derives a 16-byte VST3 class id from a plugin identifier and a role tag.
///
/// This is the plugin's persistent identity: changing the formula renames every
/// plugin to a host, invalidating saved projects. Do not modify.
pub fn fuid(id: &StrongIdentifier, tag: &[u8]) -> TUID {
    let mut seed = Vec::with_capacity(id.as_ref().to_bytes().len() + tag.len() + 1);
    seed.extend_from_slice(id.as_ref().to_bytes());
    seed.extend_from_slice(tag);
    seed.push(0);

    let high = rapidhash::v3::rapidhash_v3(&seed);
    *seed.last_mut().expect("seed is non-empty") = 1;
    let low = rapidhash::v3::rapidhash_v3(&seed);

    let mut tuid = [0 as char8; 16];
    for (slot, byte) in tuid
        .iter_mut()
        .zip(high.to_le_bytes().iter().chain(low.to_le_bytes().iter()))
    {
        *slot = *byte as char8;
    }
    tuid
}

/// Extensions and identifiers extracted from a definition for one plugin instance.
pub struct Vst3Resources {
    /// The plugin descriptor, cloned for the class-info calls.
    pub descriptor: PluginDescriptor,
    /// Audio-ports extension, if declared.
    pub audio_ports: Option<(std::sync::Arc<dyn Extension>, Vst3AudioPorts)>,
    /// Params extension, if declared.
    pub params: Option<(std::sync::Arc<dyn Extension>, Vst3Params)>,
    /// Latency extension, if declared.
    pub latency: Option<(std::sync::Arc<dyn Extension>, Vst3Latency)>,
    /// Note-ports extension, if declared.
    pub note_ports: Option<(std::sync::Arc<dyn Extension>, Vst3NotePorts)>,
    /// State extension, if declared.
    pub state: Option<(std::sync::Arc<dyn Extension>, Vst3State)>,
    /// GUI extension, if declared.
    pub gui: Option<(std::sync::Arc<dyn Extension>, Vst3Gui)>,
    /// Parameter ids indexed by declaration order.
    pub param_ids: EntityRegistry<Vst3ParamId>,
    /// `(id, min, max)` per parameter, captured once so the audio thread can
    /// convert values without touching the plugin.
    pub param_bounds: Vec<(u32, f64, f64)>,
}

impl Vst3Resources {
    /// Extract the extensions and identifiers for one plugin instance.
    pub fn new(definition: &PluginDefinition<Vst3>, plugin: &dyn Plugin) -> Self {
        let mut resources = Self {
            descriptor: definition.descriptor.clone(),
            audio_ports: None,
            params: None,
            latency: None,
            note_ports: None,
            state: None,
            gui: None,
            param_ids: EntityRegistry::from_iter(std::iter::empty()),
            param_bounds: Vec::new(),
        };

        for bridge in &definition.extensions {
            match &bridge.payload {
                Vst3Payload::Params(payload) => {
                    resources.params = Some((bridge.extension.clone(), payload.clone()));
                    if let Some(source) = bridge.extension.as_registry_source() {
                        resources.param_ids = source
                            .identifiers(plugin)
                            .into_iter()
                            .enumerate()
                            .map(|(index, identifier)| {
                                (
                                    IdentifierHash::from(identifier.downgrade()),
                                    Entity { index },
                                )
                            })
                            .collect();
                    }
                }
                Vst3Payload::AudioPorts(payload) => {
                    resources.audio_ports = Some((bridge.extension.clone(), payload.clone()));
                }
                Vst3Payload::Latency(payload) => {
                    resources.latency = Some((bridge.extension.clone(), payload.clone()));
                }
                Vst3Payload::NotePorts(payload) => {
                    resources.note_ports = Some((bridge.extension.clone(), payload.clone()));
                }
                Vst3Payload::State(payload) => {
                    resources.state = Some((bridge.extension.clone(), payload.clone()));
                }
                Vst3Payload::Gui(payload) => {
                    resources.gui = Some((bridge.extension.clone(), payload.clone()));
                }
                Vst3Payload::None => {}
            }
        }

        let param_bounds = (0..resources.param_count(plugin))
            .filter_map(|index| {
                let param = resources.param(plugin, index)?;
                let id = resources.param_id(plugin, index)?;
                Some((id, param.value.get_min(), param.value.get_max()))
            })
            .collect();
        resources.param_bounds = param_bounds;

        resources
    }

    /// Number of declared parameters.
    pub fn param_count(&self, plugin: &dyn Plugin) -> usize {
        self.params
            .as_ref()
            .map_or(0, |(ext, params)| (params.count)(ext.as_ref(), plugin))
    }

    /// Parameter descriptor at `index`.
    pub fn param<'p>(&'p self, plugin: &'p dyn Plugin, index: usize) -> Option<&'p Param> {
        let (ext, params) = self.params.as_ref()?;
        (params.get)(ext.as_ref(), plugin, index)
    }

    /// VST3 parameter id for the parameter at `index`.
    pub fn param_id(&self, plugin: &dyn Plugin, index: usize) -> Option<u32> {
        self.param(plugin, index)
            .map(|param| IdentifierHash::<u32>::from(param.symbol.downgrade()).get())
    }

    /// Declared index for a VST3 parameter id.
    pub fn param_index(&self, id: u32) -> Option<usize> {
        self.param_ids
            .get(&IdentifierHash::from(id))
            .map(|entity| entity.index)
    }

    fn bounds(&self, id: u32) -> Option<(f64, f64)> {
        self.param_bounds
            .iter()
            .find(|(param_id, _, _)| *param_id == id)
            .map(|(_, min, max)| (*min, *max))
    }

    /// Host normalized value -> plugin plain value.
    /// Host normalized value -> plugin plain value.
    pub fn plain(&self, id: u32, normalized: f64) -> Option<f64> {
        let (min, max) = self.bounds(id)?;
        Some(min + normalized.clamp(0.0, 1.0) * (max - min))
    }

    /// Plugin plain value -> host normalized value.
    /// Plugin plain value -> host normalized value.
    pub fn normalized(&self, id: u32, plain: f64) -> Option<f64> {
        let (min, max) = self.bounds(id)?;
        let range = max - min;
        Some(if range == 0.0 {
            0.0
        } else {
            ((plain - min) / range).clamp(0.0, 1.0)
        })
    }

    /// Whether every declared audio port supports 64-bit samples.
    pub fn supports_64_bit(&self, plugin: &dyn Plugin) -> bool {
        let mut any = false;
        for direction in [PortDirection::Input, PortDirection::Output] {
            for index in 0..self.audio_port_count(plugin, direction) {
                any = true;
                let supports = self
                    .audio_port(plugin, direction, index)
                    .is_some_and(|port| port.flags.contains(AudioPortFlags::SUPPORTS_64BIT));
                if !supports {
                    return false;
                }
            }
        }
        any
    }

    /// Number of audio ports in a direction.
    pub fn audio_port_count(&self, plugin: &dyn Plugin, direction: PortDirection) -> usize {
        self.audio_ports.as_ref().map_or(0, |(ext, ports)| {
            (ports.count)(ext.as_ref(), plugin, direction)
        })
    }

    /// Audio-port descriptor at `index`.
    pub fn audio_port<'p>(
        &'p self,
        plugin: &'p dyn Plugin,
        direction: PortDirection,
        index: usize,
    ) -> Option<&'p AudioPortDescriptor> {
        let (ext, ports) = self.audio_ports.as_ref()?;
        (ports.get)(ext.as_ref(), plugin, direction, index)
    }

    /// Number of note ports in a direction.
    pub fn note_port_count(&self, plugin: &dyn Plugin, direction: PortDirection) -> usize {
        self.note_ports.as_ref().map_or(0, |(ext, ports)| {
            (ports.count)(ext.as_ref(), plugin, direction)
        })
    }

    /// Note-port descriptor at `index`.
    pub fn note_port<'p>(
        &'p self,
        plugin: &'p dyn Plugin,
        direction: PortDirection,
        index: usize,
    ) -> Option<&'p doze_plugin::extensions::note_ports::NotePortDescriptor> {
        let (ext, ports) = self.note_ports.as_ref()?;
        (ports.get)(ext.as_ref(), plugin, direction, index)
    }

    #[allow(dead_code)] // consumed by the audio processor in the process-path task
    /// Reported processing latency in samples.
    pub fn latency(&self, plugin: &dyn Plugin) -> u32 {
        self.latency
            .as_ref()
            .map_or(0, |(ext, latency)| (latency.get)(ext.as_ref(), plugin))
    }
}

/// `IComponent` half of a plugin instance; owns its own plugin.
pub struct Vst3Component {
    plugin: UnsafeCell<Box<dyn Plugin>>,
    /// Extensions and identifiers captured for this instance.
    pub resources: Vst3Resources,
    midi_data: crate::events::midi::Vst3MidiData,
    controller_cid: TUID,
    sample_rate: Cell<f64>,
    max_block: Cell<u32>,
    handler: Cell<*mut IComponentHandler>,
}

impl Vst3Component {
    /// Build a component (and its plugin instance) from a definition.
    pub fn new(definition: &PluginDefinition<Vst3>) -> Self {
        let plugin = (definition.creator)();
        let resources = Vst3Resources::new(definition, plugin.as_ref());
        Self {
            plugin: UnsafeCell::new(plugin),
            resources,
            midi_data: crate::events::midi::Vst3MidiData::new(),
            controller_cid: fuid(&definition.descriptor.id, b"controller"),
            sample_rate: Cell::new(44100.0),
            max_block: Cell::new(4096),
            handler: Cell::new(std::ptr::null_mut()),
        }
    }

    fn plugin(&self) -> &dyn Plugin {
        // SAFETY: the host serializes access to a plugin instance; this borrow
        // does not overlap any mutable borrow.
        unsafe { &**self.plugin.get() }
    }
}

fn port_direction(direction: BusDirection) -> Option<PortDirection> {
    if direction == BusDirections_::kInput as BusDirection {
        Some(PortDirection::Input)
    } else if direction == BusDirections_::kOutput as BusDirection {
        Some(PortDirection::Output)
    } else {
        None
    }
}

impl vst3::Class for Vst3Component {
    type Interfaces = (IComponent, IAudioProcessor, IProcessContextRequirements);
}

impl vst3::Steinberg::IPluginBaseTrait for Vst3Component {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn initialize(&self, context: *mut FUnknown) -> tresult {
        // SAFETY: see `plugin()`; initialization happens before any concurrent use.
        unsafe { (&mut **self.plugin.get()).init() };

        if !context.is_null() {
            let mut handler = std::ptr::null_mut();
            let result = unsafe {
                ((*(*context).vtbl).queryInterface)(
                    context,
                    IComponentHandler::IID.as_ptr() as *const TUID,
                    &mut handler,
                )
            };
            if result == kResultOk {
                self.handler.set(handler as *mut IComponentHandler);
            }
        }

        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn terminate(&self) -> tresult {
        let handler = self.handler.replace(std::ptr::null_mut());
        if !handler.is_null() {
            // SAFETY: the vtbl callbacks are valid for the non-null COM pointer.
            unsafe { ((*(*handler).vtbl).base.release)(handler as *mut FUnknown) };
        }
        kResultOk
    }
}

impl IComponentTrait for Vst3Component {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getControllerClassId(&self, class_id: *mut TUID) -> tresult {
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(class_id) = (unsafe { class_id.as_mut() }) else {
            return kInvalidArgument;
        };
        *class_id = self.controller_cid;
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setIoMode(&self, _mode: IoMode) -> tresult {
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getBusCount(&self, media_type: MediaType, direction: BusDirection) -> int32 {
        let Some(direction) = port_direction(direction) else {
            return 0;
        };
        if media_type == MediaTypes_::kEvent as MediaType {
            // One event bus per note port, so instruments receive MIDI.
            return self.resources.note_port_count(self.plugin(), direction) as int32;
        }
        if media_type != MediaTypes_::kAudio as MediaType {
            return 0;
        }
        self.resources.audio_port_count(self.plugin(), direction) as int32
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getBusInfo(
        &self,
        media_type: MediaType,
        direction: BusDirection,
        index: int32,
        bus: *mut BusInfo,
    ) -> tresult {
        let Some(port_direction) = port_direction(direction) else {
            return kInvalidArgument;
        };
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(bus) = (unsafe { bus.as_mut() }) else {
            return kInvalidArgument;
        };

        if media_type == MediaTypes_::kEvent as MediaType {
            let Some(port) =
                self.resources
                    .note_port(self.plugin(), port_direction, index as usize)
            else {
                return kInvalidArgument;
            };
            bus.mediaType = MediaTypes_::kEvent as MediaType;
            bus.direction = direction;
            // Event-bus channel count is the number of MIDI channels.
            bus.channelCount = 16;
            copy_wstring(&port.name, &mut bus.name);
            bus.busType = BusTypes_::kMain as int32;
            bus.flags = BusInfo_::BusFlags_::kDefaultActive as uint32;
            return kResultOk;
        }

        if media_type != MediaTypes_::kAudio as MediaType {
            return kInvalidArgument;
        }
        let Some(port) = self
            .resources
            .audio_port(self.plugin(), port_direction, index as usize)
        else {
            return kInvalidArgument;
        };

        bus.mediaType = MediaTypes_::kAudio as MediaType;
        bus.direction = direction;
        bus.channelCount = port.group.channel_count() as int32;
        copy_wstring(&port.name, &mut bus.name);
        bus.busType = BusTypes_::kMain as int32;
        bus.flags = BusInfo_::BusFlags_::kDefaultActive as uint32;
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getRoutingInfo(
        &self,
        _in_info: *mut RoutingInfo,
        _out_info: *mut RoutingInfo,
    ) -> tresult {
        kNotImplemented
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn activateBus(
        &self,
        _media_type: MediaType,
        _direction: BusDirection,
        _index: int32,
        _state: vst3::Steinberg::TBool,
    ) -> tresult {
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setActive(&self, state: vst3::Steinberg::TBool) -> tresult {
        // SAFETY: the host serialises plugin access; no mutable alias exists.
        let plugin = unsafe { &mut **self.plugin.get() };
        let result = if state != 0 {
            plugin.activate(self.sample_rate.get(), 0, self.max_block.get())
        } else {
            plugin.deactivate();
            true
        };
        if result { kResultOk } else { kResultFalse }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setState(&self, stream: *mut IBStream) -> tresult {
        // SAFETY: the stream pointer is a valid host stream.
        let Some(bytes) = (unsafe { state_read(stream) }) else {
            return kResultFalse;
        };
        let Some((ext, state)) = &self.resources.state else {
            return kNotImplemented;
        };
        let handler = self.handler.get();
        // SAFETY: the host serialises plugin access; no mutable alias exists.
        let plugin = unsafe { &mut **self.plugin.get() };
        if (state.load)(ext.as_ref(), plugin, &bytes) {
            notify_param_values_changed(handler);
            kResultOk
        } else {
            kResultFalse
        }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getState(&self, stream: *mut IBStream) -> tresult {
        let Some((ext, state)) = &self.resources.state else {
            return kNotImplemented;
        };
        // SAFETY: the host serialises plugin access; no mutable alias exists.
        let plugin = unsafe { &**self.plugin.get() };
        let mut ok = true;
        let mut write = |chunk: &[u8]| {
            if ok && !(unsafe { state_write(stream, chunk) }) {
                ok = false;
            }
        };
        (state.save)(ext.as_ref(), plugin, &mut write);
        if ok { kResultOk } else { kResultFalse }
    }
}

impl IProcessContextRequirementsTrait for Vst3Component {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getProcessContextRequirements(&self) -> uint32 {
        0
    }
}

/// Read a VST3 `IBStream` to end, in chunks. `None` on a stream error.
/// # Safety
/// Follows the VST3 COM contract for this callback.
unsafe fn state_read(stream: *mut IBStream) -> Option<Vec<u8>> {
    if stream.is_null() {
        return None;
    }
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let mut read = 0i32;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let result = unsafe {
            ((*(*stream).vtbl).read)(
                stream,
                chunk.as_mut_ptr().cast(),
                chunk.len() as int32,
                &mut read,
            )
        };
        if result != kResultOk {
            return None;
        }
        if read <= 0 {
            break;
        }
        out.extend_from_slice(&chunk[..read as usize]);
    }
    Some(out)
}

/// Write all of `data` to a VST3 `IBStream`, in chunks. `false` on error.
/// # Safety
/// Follows the VST3 COM contract for this callback.
unsafe fn state_write(stream: *mut IBStream, data: &[u8]) -> bool {
    if stream.is_null() {
        return false;
    }
    for chunk in data.chunks(4096) {
        let mut written = 0i32;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let result = unsafe {
            ((*(*stream).vtbl).write)(
                stream,
                chunk.as_ptr() as *mut c_void,
                chunk.len() as int32,
                &mut written,
            )
        };
        if result != kResultOk || written as usize != chunk.len() {
            return false;
        }
    }
    true
}

fn notify_param_values_changed(handler: *mut IComponentHandler) {
    if handler.is_null() {
        return;
    }
    // SAFETY: the vtbl callbacks are valid for the non-null COM pointer.
    unsafe { ((*(*handler).vtbl).restartComponent)(handler, RestartFlags_::kParamValuesChanged) };
}

fn speaker_arrangement(group: PortGroup) -> Option<SpeakerArrangement> {
    match group {
        PortGroup::Mono => Some(SpeakerArr::kMono),
        PortGroup::Stereo => Some(SpeakerArr::kStereo),
        PortGroup::Ambisonic { order: 1 } => Some(SpeakerArr::kAmbi1stOrderACN),
        // ponytail: surround and higher-order ambisonics return kResultFalse.
        // Add a channel-layout table when a plugin actually needs them.
        _ => None,
    }
}

/// A host may pass a null array for a direction with zero buses; Rust slices
/// must never be built from a null pointer, even with length zero.
fn arrangements<'a>(
    ptr: *const SpeakerArrangement,
    count: i32,
) -> Option<&'a [SpeakerArrangement]> {
    if count == 0 {
        return Some(&[]);
    }
    if ptr.is_null() {
        return None;
    }
    // SAFETY: the pointer is a live COM object owned by this value.
    Some(unsafe { std::slice::from_raw_parts(ptr, count as usize) })
}

impl IAudioProcessorTrait for Vst3Component {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setBusArrangements(
        &self,
        inputs: *mut SpeakerArrangement,
        num_ins: int32,
        outputs: *mut SpeakerArrangement,
        num_outs: int32,
    ) -> tresult {
        if num_ins < 0 || num_outs < 0 {
            return kInvalidArgument;
        }
        let plugin = self.plugin();
        let inputs = arrangements(inputs, num_ins);
        let outputs = arrangements(outputs, num_outs);
        let (Some(inputs), Some(outputs)) = (inputs, outputs) else {
            return kInvalidArgument;
        };

        let matches = |arrangements: &[SpeakerArrangement],
                       direction: PortDirection,
                       resources: &Vst3Resources| {
            arrangements.len() == resources.audio_port_count(plugin, direction)
                && arrangements.iter().enumerate().all(|(index, arrangement)| {
                    resources
                        .audio_port(plugin, direction, index)
                        .and_then(|port| speaker_arrangement(port.group))
                        .is_some_and(|expected| expected == *arrangement)
                })
        };

        if matches(inputs, PortDirection::Input, &self.resources)
            && matches(outputs, PortDirection::Output, &self.resources)
        {
            kResultOk
        } else {
            kResultFalse
        }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getBusArrangement(
        &self,
        direction: BusDirection,
        index: int32,
        arrangement: *mut SpeakerArrangement,
    ) -> tresult {
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(arrangement) = (unsafe { arrangement.as_mut() }) else {
            return kInvalidArgument;
        };
        let Some(direction) = port_direction(direction) else {
            return kInvalidArgument;
        };
        let Some(port) = self
            .resources
            .audio_port(self.plugin(), direction, index as usize)
        else {
            return kInvalidArgument;
        };
        let Some(speakers) = speaker_arrangement(port.group) else {
            return kResultFalse;
        };
        *arrangement = speakers;
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn canProcessSampleSize(&self, symbolic_sample_size: int32) -> tresult {
        if symbolic_sample_size == vst3::Steinberg::Vst::SymbolicSampleSizes_::kSample32 as int32 {
            kResultOk
        } else if symbolic_sample_size
            == vst3::Steinberg::Vst::SymbolicSampleSizes_::kSample64 as int32
            && self.resources.supports_64_bit(self.plugin())
        {
            kResultOk
        } else {
            kNotImplemented
        }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getLatencySamples(&self) -> uint32 {
        self.resources.latency(self.plugin())
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setupProcessing(&self, setup: *mut ProcessSetup) -> tresult {
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(setup) = (unsafe { setup.as_mut() }) else {
            return kInvalidArgument;
        };
        self.sample_rate.set(setup.sampleRate);
        self.max_block.set(setup.maxSamplesPerBlock.max(0) as u32);
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn setProcessing(&self, state: vst3::Steinberg::TBool) -> tresult {
        // SAFETY: the host serialises plugin access; no mutable alias exists.
        let plugin = unsafe { &mut **self.plugin.get() };
        let result = if state != 0 {
            plugin.start_processing()
        } else {
            plugin.stop_processing();
            true
        };
        if result { kResultOk } else { kResultFalse }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(data) = (unsafe { data.as_mut() }) else {
            return kInvalidArgument;
        };

        let frames = data.numSamples.max(0) as usize;
        let inputs = unsafe {
            Vst3AudioBus::new(data.inputs, data.numInputs, data.symbolicSampleSize, frames)
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let outputs = unsafe {
            Vst3AudioBus::new(
                data.outputs,
                data.numOutputs,
                data.symbolicSampleSize,
                frames,
            )
        };

        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let context = unsafe { data.processContext.as_ref() };
        let steady_time = context.map_or(0, |context| {
            if context.state & ProcessContext_::StatesAndFlags_::kContTimeValid != 0 {
                context.continousTimeSamples
            } else {
                context.projectTimeSamples
            }
        });

        let mut events = crate::events::Vst3HostEvents::new(
            data.inputParameterChanges,
            data.inputEvents,
            &self.resources,
            context,
        );
        self.midi_data.reset();
        let mut sender = crate::events::Vst3EventSender::new(
            data.outputEvents,
            data.outputParameterChanges,
            &self.resources,
            &self.midi_data,
            self.handler.get(),
        );

        // SAFETY: the host serialises plugin access; no mutable alias exists.
        let plugin = unsafe { &mut **self.plugin.get() };
        let status = plugin.process(doze_plugin::process::Process {
            frames,
            steady_time,
            audio_inputs: &inputs,
            audio_outputs: &outputs,
            events: &mut events,
            sender: &mut sender,
        });

        match status {
            doze_plugin::process::Status::Error => kResultFalse,
            _ => kResultOk,
        }
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getTailSamples(&self) -> uint32 {
        0
    }
}

/// Copy a UTF-8 string into a fixed-size, NUL-terminated C buffer.
pub(crate) fn copy_cstring(source: &str, target: &mut [char8]) {
    let Some((last, head)) = target.split_last_mut() else {
        return;
    };
    let bytes = source.as_bytes();
    let len = bytes.len().min(head.len());
    for (slot, byte) in head[..len].iter_mut().zip(bytes) {
        *slot = *byte as char8;
    }
    head[len..].fill(0);
    *last = 0;
}

/// Copy a UTF-8 string into a fixed-size, NUL-terminated UTF-16 buffer.
pub(crate) fn copy_wstring(source: &str, target: &mut [TChar]) {
    let Some((last, head)) = target.split_last_mut() else {
        return;
    };
    let mut len = 0;
    for (slot, unit) in head.iter_mut().zip(source.encode_utf16()) {
        *slot = unit;
        len += 1;
    }
    head[len..].fill(0);
    *last = 0;
}

/// Reads a NUL-terminated UTF-16 string.
/// # Safety
/// Follows the VST3 COM contract for this callback.
pub(crate) unsafe fn wstring_to_string(pointer: *const TChar) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    let mut len = 0;
    // SAFETY: pointer validity follows the VST3 contract at this call site.
    while unsafe { *pointer.add(len) } != 0 {
        len += 1;
    }
    let units = unsafe { std::slice::from_raw_parts(pointer, len) };
    String::from_utf16(units).ok()
}
