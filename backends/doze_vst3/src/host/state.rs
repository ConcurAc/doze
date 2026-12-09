//! Host-side plugin state through VST3 `IBStream`.
//!
//! Saves the component's state followed by the controller's state, each
//! length-prefixed, and restores them in the same order.
//!
//! Safe: the `IBStream` implementation and the `getState`/`setState` dispatch
//! live in [`super::raw`]; this module only frames the bytes.
#![deny(unsafe_code)]

use std::sync::Arc;

use doze_host::HostState;

use super::raw::RawVst3Plugin;

/// `IBStream` accessor for one plugin instance.
pub struct Vst3State {
    raw: Arc<RawVst3Plugin>,
}

impl Vst3State {
    pub(crate) fn new(raw: Arc<RawVst3Plugin>) -> Self {
        Self { raw }
    }
}

impl HostState for Vst3State {
    fn save(&self) -> Option<Vec<u8>> {
        let component = self.raw.component_save()?;
        let controller = self.raw.controller_save()?;
        let mut out = Vec::with_capacity(4 + component.len() + controller.len());
        out.extend((component.len() as u32).to_le_bytes());
        out.extend(component);
        out.extend(controller);
        Some(out)
    }

    fn load(&self, data: &[u8]) -> bool {
        let Some((len_bytes, rest)) = data.split_first_chunk::<4>() else {
            return false;
        };
        let len = u32::from_le_bytes(*len_bytes) as usize;
        if rest.len() < len {
            return false;
        }
        let (component, controller) = rest.split_at(len);
        self.raw.component_load(component) && self.raw.controller_load(controller)
    }
}
