use doze_plugin::{
    extensions::{IntoPayload, state_context::StateContext},
    plugin::Plugin,
};

use crate::extensions::{Vst3Bridge, Vst3Payload};

impl<P: Plugin> IntoPayload<Vst3Bridge> for StateContext<P> {
    fn payload() -> Vst3Payload {
        // VST3 has no state-context distinction in `IComponent`.
        Vst3Payload::None
    }
}
