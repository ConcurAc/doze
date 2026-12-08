use doze_plugin::{
    extensions::{IntoPayload, render::Render},
    plugin::Plugin,
};

use crate::extensions::{Vst3Bridge, Vst3Payload};

impl<P: Plugin> IntoPayload<Vst3Bridge> for Render<P> {
    fn payload() -> Vst3Payload {
        // VST3 reports realtime/offline per block via `ProcessData::processMode`.
        Vst3Payload::None
    }
}
