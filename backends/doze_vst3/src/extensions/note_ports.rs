use std::any::Any;

use doze_plugin::{
    extensions::{
        Extension, IntoPayload, PluginAccess,
        audio_ports::PortDirection,
        note_ports::{NotePortDescriptor, NotePorts},
    },
    plugin::Plugin,
};

use crate::extensions::{Vst3Bridge, Vst3NotePorts, Vst3Payload};

/// VST3 has no note-ports interface (instrument routing is derived from the
/// class sub-categories). The payload exists only so `NotePorts` satisfies the
/// shared `IntoPayload` bound; nothing in the VST3 backend reads it.
impl<P: Plugin> IntoPayload<Vst3Bridge> for NotePorts<P> {
    fn payload() -> Vst3Payload {
        Vst3Payload::NotePorts(Vst3NotePorts {
            count: count::<P>,
            get: get::<P>,
        })
    }
}

fn extension<P: Plugin>(ext: &dyn Extension) -> &NotePorts<P> {
    (ext as &dyn Any)
        .downcast_ref::<NotePorts<P>>()
        .expect("VST3 note-ports extension does not match the plugin type")
}

fn count<P: Plugin>(ext: &dyn Extension, plugin: &dyn Plugin, direction: PortDirection) -> usize {
    let ports = extension::<P>(ext);
    (ports.count)(<NotePorts<P> as PluginAccess<P>>::get(plugin), direction)
}

fn get<'p, P: Plugin>(
    ext: &'p dyn Extension,
    plugin: &'p dyn Plugin,
    direction: PortDirection,
    index: usize,
) -> Option<&'p NotePortDescriptor> {
    let ports = extension::<P>(ext);
    (ports.get)(
        <NotePorts<P> as PluginAccess<P>>::get(plugin),
        direction,
        index,
    )
}
