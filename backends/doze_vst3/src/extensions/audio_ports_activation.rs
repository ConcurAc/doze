use doze_plugin::{
    extensions::{IntoPayload, audio_ports_activation::AudioPortsActivation},
    plugin::Plugin,
};

use crate::extensions::{Vst3Bridge, Vst3Payload};

impl<P: Plugin> IntoPayload<Vst3Bridge> for AudioPortsActivation<P> {
    fn payload() -> Vst3Payload {
        // No VST3 equivalent; bus activation is host-driven through setBusArrangements.
        Vst3Payload::None
    }
}
