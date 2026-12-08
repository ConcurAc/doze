use std::any::Any;

use doze_plugin::{
    extensions::{
        Extension, IntoPayload, PluginAccess,
        audio_ports::{AudioPortDescriptor, AudioPorts, PortDirection},
    },
    plugin::Plugin,
};

use crate::extensions::{Vst3AudioPorts, Vst3Bridge, Vst3Payload};

impl<P: Plugin> IntoPayload<Vst3Bridge> for AudioPorts<P> {
    fn payload() -> Vst3Payload {
        Vst3Payload::AudioPorts(Vst3AudioPorts {
            count: count::<P>,
            get: get::<P>,
        })
    }
}

fn extension<P: Plugin>(ext: &dyn Extension) -> &AudioPorts<P> {
    (ext as &dyn Any)
        .downcast_ref::<AudioPorts<P>>()
        .expect("VST3 audio-ports extension does not match the plugin type")
}

fn count<P: Plugin>(ext: &dyn Extension, plugin: &dyn Plugin, direction: PortDirection) -> usize {
    let ports = extension::<P>(ext);
    (ports.count)(<AudioPorts<P> as PluginAccess<P>>::get(plugin), direction)
}

fn get<'p, P: Plugin>(
    ext: &'p dyn Extension,
    plugin: &'p dyn Plugin,
    direction: PortDirection,
    index: usize,
) -> Option<&'p AudioPortDescriptor> {
    let ports = extension::<P>(ext);
    (ports.get)(
        <AudioPorts<P> as PluginAccess<P>>::get(plugin),
        direction,
        index,
    )
}
