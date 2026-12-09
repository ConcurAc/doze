//! A loaded, activated CLAP plugin instance, plus its accessors.
//!
//! Safe: creation and every plugin callback dispatch happen in
//! [`super::raw`]; this module only routes the host-facing API.
#![deny(unsafe_code)]

use std::path::Path;
use std::sync::Arc;

use clap_sys::process::clap_process;
use doze_host::HostError;

use super::library::ClapLibrary;
use super::raw::RawClapPlugin;

/// A loaded, activated CLAP plugin instance.
pub struct ClapInstance {
    inner: Arc<RawClapPlugin>,
    channels: usize,
}

impl ClapInstance {
    /// Convenience: load a library and instantiate one plugin from it.
    pub fn load(
        path: &Path,
        sample_rate: f64,
        channels: usize,
        frames: usize,
    ) -> Result<Self, HostError> {
        ClapLibrary::load(path)?.instantiate(sample_rate, channels, frames)
    }

    pub(crate) fn create(
        library: Arc<ClapLibrary>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        class: usize,
    ) -> Result<Self, HostError> {
        if channels == 0 || frames == 0 {
            return Err(HostError::Load("channels and frames must be > 0".into()));
        }
        let inner = RawClapPlugin::create(library, sample_rate, channels, frames, class)?;
        Ok(Self { inner, channels })
    }

    /// Tell the host callbacks that this thread is rendering audio.
    pub(crate) fn mark_audio_thread(&self) {
        self.inner.mark_audio_thread();
    }

    /// Run the plugin's process callback.
    pub(crate) fn process(&self, process: &clap_process) {
        self.inner.process(process);
    }

    /// Drain queued parameter events into `out`.
    pub(crate) fn take_param_events(&self, out: &mut [clap_sys::events::clap_event_param_value]) -> usize {
        self.inner.take_param_events(out)
    }

    /// The plugin's reported latency, or `0`.
    pub(crate) fn latency(&self) -> usize {
        self.inner.latency()
    }

    /// Validated channel count.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Channels on the plugin's input port (0 for instruments).
    pub(crate) fn input_channels(&self) -> usize {
        self.inner.input_channels()
    }

    /// Channel count of every output port (the main bus is index 0).
    pub(crate) fn output_ports(&self) -> Vec<usize> {
        self.inner.output_ports()
    }

    /// Maximum block size the plugin was activated with.
    pub(crate) fn frames(&self) -> usize {
        self.inner.frames()
    }

    /// The parameter-event limits this instance was created with.
    pub(crate) fn options(&self) -> doze_host::HostOptions {
        self.inner.options()
    }

    /// The plugin's GUI, if it exposes `clap.gui`.
    pub fn gui(&self) -> Option<super::gui::ClapGui> {
        super::gui::ClapGui::new(self.inner.clone())
    }

    /// The plugin's parameters, if it exposes `clap.params`.
    pub fn params(&self) -> Option<super::params::ClapParams> {
        super::params::ClapParams::new(self.inner.clone())
    }

    /// The plugin's state, if it exposes `clap.state`.
    pub fn state(&self) -> Option<super::state::ClapState> {
        super::state::ClapState::new(self.inner.clone())
    }
}
