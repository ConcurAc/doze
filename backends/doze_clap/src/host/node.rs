//! Wrap a [`ClapInstance`] as a [`doze_graph`] node, feeding CLAP the graph's
//! planar buffers directly (no copy).
//!
//! Safe apart from one [`Send`] claim justified below: the plugin callback
//! dispatch happens in [`super::raw`].
#![deny(unsafe_code)]

use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};

use clap_sys::{
    audio_buffer::clap_audio_buffer,
    events::{clap_input_events, clap_output_events},
    process::clap_process,
};
use doze_graph::{Block, BlockMut, Node};

use super::instance::ClapInstance;
use super::raw;

/// Wraps a loaded [`ClapInstance`] as a graph node.
pub struct ClapNode {
    instance: ClapInstance,
    input_ptrs: Vec<*mut f32>,
    output_ptrs: Vec<*mut f32>,
    in_buffer: clap_audio_buffer,
    out_buffer: clap_audio_buffer,
    in_events: clap_input_events,
    out_events: clap_output_events,
    event_buf: raw::InputEventBuf,
}

// SAFETY: `ClapNode` owns its `ClapInstance` and only shares raw pointers that
// point into its own `input_ptrs`/`output_ptrs` buffers; moving it across
// threads does not move the plugin or invalidate those pointers.
#[allow(unsafe_code)]
unsafe impl Send for ClapNode {}

impl ClapNode {
    /// Wrap an activated instance.
    pub fn new(instance: ClapInstance) -> Self {
        let channels = instance.channels();
        let event_buf = raw::InputEventBuf::new(instance.options().param_batch_size);
        let mut input_ptrs = vec![null_mut(); channels];
        let mut output_ptrs = vec![null_mut(); channels];
        let in_buffer = clap_audio_buffer {
            data32: input_ptrs.as_mut_ptr(),
            data64: null_mut(),
            channel_count: channels as u32,
            latency: 0,
            constant_mask: 0,
        };
        let out_buffer = clap_audio_buffer {
            data32: output_ptrs.as_mut_ptr(),
            data64: null_mut(),
            channel_count: channels as u32,
            latency: 0,
            constant_mask: 0,
        };
        Self {
            instance,
            input_ptrs,
            output_ptrs,
            in_buffer,
            out_buffer,
            in_events: clap_input_events {
                ctx: null_mut(),
                size: Some(raw::events_size),
                get: Some(raw::events_get),
            },
            out_events: clap_output_events {
                ctx: null_mut(),
                try_push: Some(raw::events_try_push),
            },
            event_buf,
        }
    }
}

impl Node<f32> for ClapNode {
    fn process(&mut self, input: Block<'_, f32>, mut output: BlockMut<'_, f32>) {
        self.instance.mark_audio_thread();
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

        // Drain queued parameter changes into the input event table, then hand
        // the plugin a live view of it for this block.
        self.event_buf.clear();
        let count = self.instance.take_param_events(&mut self.event_buf.events);
        self.event_buf.events.truncate(count);
        self.in_events.ctx = &self.event_buf as *const raw::InputEventBuf as *mut c_void;

        let process = clap_process {
            steady_time: -1,
            frames_count: frames as u32,
            transport: null(),
            audio_inputs: &self.in_buffer,
            audio_outputs: &mut self.out_buffer,
            audio_inputs_count: 1,
            audio_outputs_count: 1,
            in_events: &self.in_events,
            out_events: &self.out_events,
        };

        self.instance.process(&process);
    }

    fn latency(&self) -> usize {
        self.instance.latency()
    }
}
