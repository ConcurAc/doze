//! A loaded, initialized and activated VST3 plugin instance.
//!
//! Safe: creation, teardown, and every COM dispatch happen in [`super::raw`];
//! this module only routes the host-facing API to the refcounted plugin.
#![deny(unsafe_code)]

use std::sync::Arc;

use doze_host::{GuiHost, HostError};

use super::gui::Vst3Gui;
use super::library::Vst3Library;
use super::params::Vst3Params;
use super::raw::RawVst3Plugin;
use super::state::Vst3State;

/// A loaded, activated VST3 plugin instance.
pub struct Vst3Instance {
    inner: Arc<RawVst3Plugin>,
}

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
        Ok(Self {
            inner: RawVst3Plugin::create(library, sample_rate, channels, frames)?,
        })
    }

    /// The instance's validated channel count.
    pub fn channels(&self) -> usize {
        self.inner.channels()
    }

    /// Install the sink that receives this instance's GUI resize requests.
    ///
    /// Call once, before [`gui`](Self::gui). Later calls are ignored.
    pub fn set_gui_host(&self, host: Arc<dyn GuiHost>) {
        self.inner.set_gui_host(host);
    }

    /// The plugin's parameters, if the controller exposes any.
    pub fn params(&self) -> Option<Vst3Params> {
        (self.inner.param_count() > 0).then(|| Vst3Params::new(self.inner.clone()))
    }

    /// The plugin's serializable state.
    pub fn state(&self) -> Option<Vst3State> {
        Some(Vst3State::new(self.inner.clone()))
    }

    /// The plugin's GUI, if the controller exposes a view.
    pub fn gui(&self) -> Option<Vst3Gui> {
        Vst3Gui::new(self.inner.clone())
    }

    /// Run the plugin's process callback.
    pub(crate) fn process(&self, data: &mut vst3::Steinberg::Vst::ProcessData) {
        self.inner.process(data);
    }

    /// The plugin's reported latency, or `0`.
    pub(crate) fn latency(&self) -> usize {
        self.inner.latency()
    }
}
