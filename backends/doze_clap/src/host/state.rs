//! Host-side view of a CLAP plugin's `clap.state` extension.
//!
//! This module is safe: the `clap_ostream`/`clap_istream` callbacks and all
//! plugin dispatch live in [`super::raw`].
#![deny(unsafe_code)]

use std::sync::Arc;

use doze_host::HostState;

use super::raw::RawClapPlugin;

/// `clap.state` accessor for one plugin instance.
pub struct ClapState {
    raw: Arc<RawClapPlugin>,
}

impl ClapState {
    /// Wrap a plugin's `clap.state`, or `None` when it exposes none.
    pub(crate) fn new(raw: Arc<RawClapPlugin>) -> Option<Self> {
        raw.has_state().then_some(Self { raw })
    }
}

impl HostState for ClapState {
    fn save(&self) -> Option<Vec<u8>> {
        self.raw.save_state()
    }

    fn load(&self, data: &[u8]) -> bool {
        self.raw.load_state(data)
    }
}
