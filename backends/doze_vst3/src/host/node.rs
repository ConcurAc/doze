//! Wraps a [`Vst3Instance`] as a graph node, feeding VST3 the graph's planar
//! buffers directly (no copy).
//!
//! Safe apart from one [`Send`] claim justified below: the process dispatch
//! lives in [`super::raw`].
#![deny(unsafe_code)]

use std::ptr::null_mut;

use doze_graph::{Block, BlockMut, Node};
use vst3::Steinberg::Vst::{AudioBusBuffers, ProcessData, ProcessModes_, SymbolicSampleSizes_};

use super::instance::Vst3Instance;

/// A loaded, activated VST3 plugin instance.
pub struct Vst3Node {
    instance: Vst3Instance,
    input_ptrs: Vec<*mut f32>,
    output_ptrs: Vec<*mut f32>,
}

// SAFETY: `Vst3Node` owns its instance and only stores pointers into its own
// buffers; moving it across threads does not move the plugin.
#[allow(unsafe_code)]
unsafe impl Send for Vst3Node {}

impl Vst3Node {
    /// Wrap an activated instance.
    pub fn new(instance: Vst3Instance) -> Self {
        let channels = instance.channels();
        Self {
            instance,
            input_ptrs: vec![null_mut(); channels],
            output_ptrs: vec![null_mut(); channels],
        }
    }
}

impl Node<f32> for Vst3Node {
    fn process(&mut self, input: Block<'_, f32>, mut output: BlockMut<'_, f32>) {
        let channels = self.instance.channels();
        let frames = input.frames().min(output.frames());
        if frames == 0 {
            return;
        }
        for c in 0..channels {
            let Some(src) = input.channel(c) else { return };
            self.input_ptrs[c] = src.as_ptr() as *mut f32;
            let Some(dst) = output.channel_mut(c) else {
                return;
            };
            self.output_ptrs[c] = dst.as_mut_ptr();
        }

        let mut in_bus = AudioBusBuffers {
            numChannels: channels as i32,
            silenceFlags: 0,
            __field0: vst3::Steinberg::Vst::AudioBusBuffers__type0 {
                channelBuffers32: self.input_ptrs.as_mut_ptr(),
            },
        };
        let mut out_bus = AudioBusBuffers {
            numChannels: channels as i32,
            silenceFlags: 0,
            __field0: vst3::Steinberg::Vst::AudioBusBuffers__type0 {
                channelBuffers32: self.output_ptrs.as_mut_ptr(),
            },
        };

        let mut data = ProcessData {
            processMode: ProcessModes_::kRealtime as i32,
            symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
            numSamples: frames as i32,
            numInputs: 1,
            numOutputs: 1,
            inputs: &mut in_bus,
            outputs: &mut out_bus,
            inputParameterChanges: null_mut(),
            outputParameterChanges: null_mut(),
            inputEvents: null_mut(),
            outputEvents: null_mut(),
            processContext: null_mut(),
        };

        self.instance.process(&mut data);
    }

    fn latency(&self) -> usize {
        self.instance.latency()
    }
}
