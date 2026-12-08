use doze_plugin::{extensions::{IntoPayload, tail::Tail}, plugin::Plugin};

use crate::extensions::{Vst3Bridge, Vst3Payload};

impl<P: Plugin> IntoPayload<Vst3Bridge> for Tail<P> {
    fn payload() -> Vst3Payload {
        // VST3 has no tail-length getter; nothing to expose.
        Vst3Payload::None
    }
}
