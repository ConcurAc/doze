use std::ptr::{null, null_mut};

use clap_sys::{
    audio_buffer::clap_audio_buffer,
    events::{clap_event_header, clap_input_events, clap_output_events},
    ext::latency::{CLAP_EXT_LATENCY, clap_plugin_latency},
    plugin::clap_plugin,
    process::clap_process,
};
use doze_graph::{Block, BlockMut, Node};

use super::instance::ClapInstance;

/// Wraps a loaded [`ClapInstance`] as a graph node, feeding CLAP the graph's
/// planar buffers directly (no copy).
pub struct ClapNode {
    instance: ClapInstance,
    input_ptrs: Vec<*mut f32>,
    output_ptrs: Vec<*mut f32>,
    in_buffer: clap_audio_buffer,
    out_buffer: clap_audio_buffer,
    in_events: clap_input_events,
    out_events: clap_output_events,
}

// SAFETY: `ClapNode` owns its `ClapInstance` and only shares raw pointers that
// point into its own buffers; moving it across threads does not move the plugin.
unsafe impl Send for ClapNode {}

impl ClapNode {
    /// Wrap an activated instance.
    pub fn new(instance: ClapInstance) -> Self {
        let channels = instance.channels();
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
                size: Some(events_size),
                get: Some(events_get),
            },
            out_events: clap_output_events {
                ctx: null_mut(),
                try_push: Some(events_try_push),
            },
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

        let plugin = self.instance.plugin();
        // SAFETY: `plugin` is a valid, live plugin pointer owned by the instance.
        if let Some(process_fn) = unsafe { (*plugin).process } {
            // SAFETY: `process_fn` is the plugin's process callback; all buffers
            // and pointers in `process` are live for the call.
            unsafe { process_fn(plugin, &process) };
        }
    }

    fn latency(&self) -> usize {
        plugin_latency(self.instance.plugin())
    }
}

/// Report the plugin's `clap.latency`, or `0` when it exposes none.
fn plugin_latency(plugin: *const clap_plugin) -> usize {
    // SAFETY: `plugin` is a valid, live plugin pointer owned by the node.
    let Some(get_extension) = (unsafe { (*plugin).get_extension }) else {
        return 0;
    };
    // SAFETY: `get_extension` is the plugin callback and `plugin` is valid.
    let ext = unsafe { get_extension(plugin, CLAP_EXT_LATENCY.as_ptr()) };
    if ext.is_null() {
        return 0;
    }
    // SAFETY: a non-null result points to a valid `clap_plugin_latency`.
    let latency = unsafe { *(ext as *const clap_plugin_latency) };
    let Some(get) = latency.get else {
        return 0;
    };
    // SAFETY: `get` is the plugin callback and `plugin` is valid.
    unsafe { get(plugin) as usize }
}

/// `clap_input_events.size` callback; this host feeds no events.
///
/// # Safety
/// `_list` is unused.
unsafe extern "C" fn events_size(_list: *const clap_input_events) -> u32 {
    0
}

/// `clap_input_events.get` callback; always null (no input events).
///
/// # Safety
/// `_list`/`_index` are unused.
unsafe extern "C" fn events_get(
    _list: *const clap_input_events,
    _index: u32,
) -> *const clap_event_header {
    null()
}

/// `clap_output_events.try_push` callback; drops events, reports success.
///
/// # Safety
/// `_list`/`_event` are unused.
unsafe extern "C" fn events_try_push(
    _list: *const clap_output_events,
    _event: *const clap_event_header,
) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use std::ffi::{c_char, c_void};

    use super::*;

    static LATENCY_EXT: clap_plugin_latency = clap_plugin_latency {
        get: Some(fake_get_latency),
    };

    unsafe extern "C" fn fake_get_latency(_plugin: *const clap_plugin) -> u32 {
        128
    }

    unsafe extern "C" fn fake_get_extension(
        _plugin: *const clap_plugin,
        id: *const c_char,
    ) -> *const c_void {
        // SAFETY: the plugin calls `get_extension` with a valid C string id.
        let id = unsafe { std::ffi::CStr::from_ptr(id) };
        if id == CLAP_EXT_LATENCY {
            &LATENCY_EXT as *const clap_plugin_latency as *const c_void
        } else {
            null()
        }
    }

    #[test]
    fn latency_comes_from_extension() {
        // SAFETY: zero-initialized `clap_plugin`; only `get_extension` is read.
        let mut plugin: clap_plugin = unsafe { std::mem::zeroed() };
        plugin.get_extension = Some(fake_get_extension);
        assert_eq!(plugin_latency(&plugin), 128);
    }

    #[test]
    fn latency_defaults_to_zero_without_extension() {
        // SAFETY: zero-initialized `clap_plugin`; `get_extension` is null.
        let plugin: clap_plugin = unsafe { std::mem::zeroed() };
        assert_eq!(plugin_latency(&plugin), 0);
    }
}
