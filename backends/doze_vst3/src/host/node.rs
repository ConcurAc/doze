//! Wraps a [`Vst3Instance`] as a graph node, feeding VST3 the graph's planar
//! buffers directly (no copy).
//!
//! Safe apart from one [`Send`] claim justified below: the process dispatch
//! lives in [`super::raw`].
#![deny(unsafe_code)]

use std::ptr::null_mut;

use doze_common::sample::{SampleFormat, SampleFormatOf};
use doze_graph::{Block, BlockMut, Node};
use vst3::Steinberg::Vst::{
    AudioBusBuffers, AudioBusBuffers__type0, IParameterChanges, ProcessData, ProcessModes_,
    SymbolicSampleSizes_,
};
use vst3::ComWrapper;

use super::instance::Vst3Instance;
use super::param_changes::HostParamChanges;

/// A loaded, activated VST3 plugin instance.
///
/// `S` is the sample type the instance was activated for (`f32` or `f64`).
pub struct Vst3Node<S = f32> {
    instance: Vst3Instance,
    input_ptrs: Vec<*mut S>,
    output_ptrs: Vec<*mut S>,
    in_changes: ComWrapper<HostParamChanges>,
    out_changes: ComWrapper<HostParamChanges>,
    // Reused drain buffer so the audio thread never allocates per block.
    event_buf: Vec<(u32, f64)>,
    // Raw interface pointers cached at construction so the audio thread never
    // re-queries (or panics) per block. Valid while the wrappers are held.
    in_changes_ptr: *mut IParameterChanges,
    out_changes_ptr: *mut IParameterChanges,
}

// SAFETY: `Vst3Node` owns its instance and only stores pointers into its own
// buffers; moving it across threads does not move the plugin.
#[allow(unsafe_code)]
unsafe impl<S> Send for Vst3Node<S> {}

fn symbolic(format: SampleFormat) -> i32 {
    match format {
        SampleFormat::F32 => SymbolicSampleSizes_::kSample32 as i32,
        SampleFormat::F64 => SymbolicSampleSizes_::kSample64 as i32,
    }
}

fn bus<S: SampleFormatOf>(num_channels: i32, channel_buffers: *mut *mut S) -> AudioBusBuffers {
    let __field0 = match S::FORMAT {
        SampleFormat::F32 => AudioBusBuffers__type0 {
            channelBuffers32: channel_buffers as *mut *mut f32,
        },
        SampleFormat::F64 => AudioBusBuffers__type0 {
            channelBuffers64: channel_buffers as *mut *mut f64,
        },
    };
    AudioBusBuffers {
        numChannels: num_channels,
        silenceFlags: 0,
        __field0,
    }
}

impl<S: SampleFormatOf> Vst3Node<S> {
    /// Wrap an activated instance.
    pub fn new(instance: Vst3Instance) -> Self {
        assert_eq!(
            instance.sample_format(),
            S::FORMAT,
            "Vst3Node sample type must match the instance's activated format"
        );
        let channels = instance.channels();
        let param_count = instance.param_count();
        // One point per parameter is enough for host sets (they merge);
        // the plugin may write a ramp of points into the output side.
        let in_changes = ComWrapper::new(HostParamChanges::new(param_count, 1));
        let out_changes = ComWrapper::new(HostParamChanges::new(param_count, 16));
        // Resolve the interface pointers once, off the audio thread.
        let ptr_of = |changes: &ComWrapper<HostParamChanges>| {
            changes
                .as_com_ref::<IParameterChanges>()
                .expect("IParameterChanges is in the class interface list")
                .as_ptr()
        };
        let in_changes_ptr = ptr_of(&in_changes);
        let out_changes_ptr = ptr_of(&out_changes);
        let event_buf = vec![(0u32, 0.0f64); instance.options().param_batch_size.max(1)];
        Self {
            instance,
            input_ptrs: vec![null_mut(); channels],
            output_ptrs: vec![null_mut(); channels],
            in_changes,
            out_changes,
            event_buf,
            in_changes_ptr,
            out_changes_ptr,
        }
    }
}

impl<S: SampleFormatOf> Node<S> for Vst3Node<S> {
    fn process(&mut self, input: Block<'_, S>, mut output: BlockMut<'_, S>) {
        let channels = self.instance.channels();
        let frames = input.frames().min(output.frames());
        if frames == 0 {
            return;
        }
        for c in 0..channels {
            let Some(src) = input.channel(c) else { return };
            self.input_ptrs[c] = src.as_ptr() as *mut S;
            let Some(dst) = output.channel_mut(c) else {
                return;
            };
            self.output_ptrs[c] = dst.as_mut_ptr();
        }

        // Stage queued host parameter changes for the component; the plugin's
        // own changes are queued after processing for the control thread.
        self.in_changes.reset();
        let count = self.instance.take_param_events(&mut self.event_buf);
        for &(id, value) in &self.event_buf[..count] {
            self.in_changes.push_input(id, value);
        }
        self.out_changes.reset();

        let mut in_bus = bus::<S>(channels as i32, self.input_ptrs.as_mut_ptr());
        let mut out_bus = bus::<S>(channels as i32, self.output_ptrs.as_mut_ptr());

        let mut data = ProcessData {
            processMode: ProcessModes_::kRealtime as i32,
            symbolicSampleSize: symbolic(S::FORMAT),
            numSamples: frames as i32,
            numInputs: 1,
            numOutputs: 1,
            inputs: &mut in_bus,
            outputs: &mut out_bus,
            inputParameterChanges: self.in_changes_ptr,
            outputParameterChanges: self.out_changes_ptr,
            inputEvents: null_mut(),
            outputEvents: null_mut(),
            processContext: null_mut(),
        };

        self.instance.process(&mut data);
        self.instance.collect_output(&self.out_changes);
    }

    fn latency(&self) -> usize {
        self.instance.latency()
    }
}
