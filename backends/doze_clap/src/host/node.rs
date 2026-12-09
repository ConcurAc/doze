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
    in_buffer: clap_audio_buffer,
    /// One pointer array per output port (the main bus is port 0).
    output_ptrs: Vec<Vec<*mut f32>>,
    out_buffers: Vec<clap_audio_buffer>,
    /// Discard scratch for auxiliary output ports, one buffer per channel.
    #[allow(dead_code)]
    aux: Vec<Vec<f32>>,
    in_events: clap_input_events,
    out_events: clap_output_events,
    event_buf: raw::InputEventBuf,
}

// SAFETY: `ClapNode` owns its `ClapInstance` and only shares raw pointers that
// point into its own buffers; moving it across threads does not move the plugin
// and the buffers live on the heap, so their addresses stay stable.
#[allow(unsafe_code)]
unsafe impl Send for ClapNode {}

impl ClapNode {
    /// Wrap an activated instance.
    pub fn new(instance: ClapInstance) -> Self {
        let inputs = instance.input_channels();
        let ports = instance.output_ports();
        let frames = instance.frames();
        let event_buf = raw::InputEventBuf::new(instance.options().param_batch_size);
        let mut input_ptrs = vec![null_mut(); inputs];
        let in_buffer = clap_audio_buffer {
            data32: input_ptrs.as_mut_ptr(),
            data64: null_mut(),
            channel_count: inputs as u32,
            latency: 0,
            constant_mask: 0,
        };

        // Auxiliary outputs are mixed nowhere yet, but the plugin still needs
        // writable buffers for every advertised port.
        let mut aux: Vec<Vec<f32>> = ports
            .iter()
            .skip(1)
            .flat_map(|&channels| (0..channels).map(|_| vec![0.0; frames]))
            .collect();
        let mut aux_iter = aux.iter_mut();
        let mut output_ptrs = Vec::with_capacity(ports.len());
        for (port, &channels) in ports.iter().enumerate() {
            let ptrs: Vec<*mut f32> = (0..channels)
                .map(|_| {
                    if port == 0 {
                        null_mut()
                    } else {
                        aux_iter.next().map_or(null_mut(), |buffer| buffer.as_mut_ptr())
                    }
                })
                .collect();
            output_ptrs.push(ptrs);
        }
        let out_buffers: Vec<clap_audio_buffer> = output_ptrs
            .iter_mut()
            .zip(&ports)
            .map(|(ptrs, &channels)| clap_audio_buffer {
                data32: ptrs.as_mut_ptr(),
                data64: null_mut(),
                channel_count: channels as u32,
                latency: 0,
                constant_mask: 0,
            })
            .collect();

        Self {
            instance,
            input_ptrs,
            in_buffer,
            output_ptrs,
            out_buffers,
            aux,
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
        let inputs = self.instance.input_channels();
        let frames = input.frames().min(output.frames());
        if frames == 0 {
            return;
        }
        for (c, ptr) in self.input_ptrs.iter_mut().enumerate().take(inputs) {
            let Some(src) = input.channel(c) else { return };
            *ptr = src.as_ptr() as *mut f32;
        }
        let Some(main) = self.output_ptrs.first_mut() else {
            return;
        };
        for (c, ptr) in main.iter_mut().enumerate() {
            let Some(dst) = output.channel_mut(c) else {
                return;
            };
            *ptr = dst.as_mut_ptr();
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
            audio_inputs: if inputs == 0 { null() } else { &self.in_buffer },
            audio_outputs: self.out_buffers.as_mut_ptr(),
            audio_inputs_count: if inputs == 0 { 0 } else { 1 },
            audio_outputs_count: self.out_buffers.len() as u32,
            in_events: &self.in_events,
            out_events: &self.out_events,
        };

        self.instance.process(&process);
    }

    fn latency(&self) -> usize {
        self.instance.latency()
    }
}
