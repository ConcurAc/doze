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
    ) -> Result<Self, HostError> {
        if channels == 0 || frames == 0 {
            return Err(HostError::Load("channels and frames must be > 0".into()));
        }
        let inner = RawClapPlugin::create(library, sample_rate, channels, frames)?;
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

    /// The plugin's reported latency, or `0`.
    pub(crate) fn latency(&self) -> usize {
        self.inner.latency()
    }

    /// Validated channel count.
    pub fn channels(&self) -> usize {
        self.channels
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

    /// Install the sink that receives this instance's GUI requests
    /// (`clap_host_gui` resize/show/hide/close callbacks).
    ///
    /// Call once, before showing the editor. Later calls are ignored.
    pub fn set_gui_host(&self, host: Arc<dyn doze_host::GuiHost>) {
        self.inner.set_gui_host(host);
    }
}
