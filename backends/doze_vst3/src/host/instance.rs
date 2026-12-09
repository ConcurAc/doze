//! A loaded, initialized and activated VST3 plugin instance.
//!
//! Safe: creation, teardown, and every COM dispatch happen in [`super::raw`];
//! this module only routes the host-facing API to the refcounted plugin.
#![deny(unsafe_code)]

use std::sync::Arc;

use doze_host::HostError;
use vst3::Steinberg::TUID;

use super::gui::Vst3Gui;
use super::library::Vst3Library;
use super::param_changes::HostParamChanges;
use super::params::Vst3Params;
use super::raw::RawVst3Plugin;
use super::state::Vst3State;

/// A loaded, activated VST3 plugin instance.
pub struct Vst3Instance {
    inner: Arc<RawVst3Plugin>,
    format: doze_common::sample::SampleFormat,
}

impl Vst3Instance {
    pub(crate) fn create(
        library: Arc<Vst3Library>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
        format: doze_common::sample::SampleFormat,
        component_cid: TUID,
        controller_cid: TUID,
    ) -> Result<Self, HostError> {
        if channels == 0 || frames == 0 {
            return Err(HostError::Load("channels and frames must be > 0".into()));
        }
        Ok(Self {
            inner: RawVst3Plugin::create(
                library,
                sample_rate,
                channels,
                frames,
                format,
                component_cid,
                controller_cid,
            )?,
            format,
        })
    }

    /// The sample format this instance was activated for.
    pub fn sample_format(&self) -> doze_common::sample::SampleFormat {
        self.format
    }

    /// The instance's validated channel count.
    pub fn channels(&self) -> usize {
        self.inner.channels()
    }

    /// The parameter-event limits this instance was created with.
    pub(crate) fn options(&self) -> doze_host::HostOptions {
        self.inner.options()
    }

    /// Number of parameters the controller exposes.
    pub(crate) fn param_count(&self) -> usize {
        self.inner.param_count()
    }

    /// Drain queued parameter changes into `out`.
    pub(crate) fn take_param_events(&self, out: &mut [(u32, f64)]) -> usize {
        self.inner.take_param_events(out)
    }

    /// Collect the plugin's output parameter changes for the control thread.
    pub(crate) fn collect_output(&self, changes: &HostParamChanges) {
        self.inner.collect_output(changes);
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
