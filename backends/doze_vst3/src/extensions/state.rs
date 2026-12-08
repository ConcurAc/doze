use std::any::Any;

use doze_plugin::{
    extensions::{Extension, IntoPayload, PluginAccess, state::State},
    plugin::Plugin,
};

use crate::extensions::{Vst3Bridge, Vst3Payload, Vst3State};

impl<P: Plugin> IntoPayload<Vst3Bridge> for State<P> {
    fn payload() -> Vst3Payload {
        Vst3Payload::State(Vst3State {
            save: save::<P>,
            load: load::<P>,
        })
    }
}

fn extension<P: Plugin>(ext: &dyn Extension) -> &State<P> {
    (ext as &dyn Any)
        .downcast_ref::<State<P>>()
        .expect("VST3 state extension does not match the plugin type")
}

fn save<P: Plugin>(ext: &dyn Extension, plugin: &dyn Plugin, write: &mut dyn FnMut(&[u8])) {
    let state = extension::<P>(ext);
    (state.save)(<State<P> as PluginAccess<P>>::get(plugin), write)
}

fn load<P: Plugin>(ext: &dyn Extension, plugin: &mut dyn Plugin, data: &[u8]) -> bool {
    let state = extension::<P>(ext);
    (state.load)(<State<P> as PluginAccess<P>>::get_mut(plugin), data)
}
