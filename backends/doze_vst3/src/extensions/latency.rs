use std::any::Any;

use doze_plugin::{
    extensions::{Extension, IntoPayload, PluginAccess, latency::Latency},
    plugin::Plugin,
};

use crate::extensions::{Vst3Bridge, Vst3Latency, Vst3Payload};

impl<P: Plugin> IntoPayload<Vst3Bridge> for Latency<P> {
    fn payload() -> Vst3Payload {
        Vst3Payload::Latency(Vst3Latency { get: get::<P> })
    }
}

fn extension<P: Plugin>(ext: &dyn Extension) -> &Latency<P> {
    (ext as &dyn Any)
        .downcast_ref::<Latency<P>>()
        .expect("VST3 latency extension does not match the plugin type")
}

fn get<P: Plugin>(ext: &dyn Extension, plugin: &dyn Plugin) -> u32 {
    let latency = extension::<P>(ext);
    (latency.get)(<Latency<P> as PluginAccess<P>>::get(plugin))
}
