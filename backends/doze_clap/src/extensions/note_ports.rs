use std::{ffi::c_void, marker::PhantomData};

use clap_sys::{
    ext::note_ports::{
        CLAP_EXT_NOTE_PORTS, CLAP_NOTE_DIALECT_CLAP, CLAP_NOTE_DIALECT_MIDI,
        CLAP_NOTE_DIALECT_MIDI_MPE, CLAP_NOTE_DIALECT_MIDI2, clap_note_port_info,
        clap_plugin_note_ports,
    },
    plugin::clap_plugin,
};

use doze_common::identifier::WeakIdentifier;
use doze_plugin::{
    extensions::{
        IntoPayload, PluginAccess,
        audio_ports::PortDirection,
        note_ports::{NoteDialects, NotePorts},
    },
    plugin::Plugin,
};

use crate::{
    ClapId,
    extensions::{ClapBridge, ClapExtensionDescriptor, ClapExtensions},
    plugin::ClapPluginWrapper,
};

impl<P: Plugin> IntoPayload<ClapBridge> for NotePorts<P> {
    fn payload() -> ClapExtensions {
        ClapNotePorts::<P>::CLAP_EXTENSION
    }
}

struct ClapNotePorts<P: Plugin>(PhantomData<P>);

impl<P: Plugin> ClapNotePorts<P> {
    const CLAP_EXTENSION: ClapExtensions = &[ClapExtensionDescriptor {
        id: WeakIdentifier::from_cstr(CLAP_EXT_NOTE_PORTS),
        vtable: &clap_plugin_note_ports {
            count: Some(Self::count),
            get: Some(Self::get),
        } as *const _ as *const c_void,
    }];
}

impl<P: Plugin> ClapNotePorts<P> {
    /// `clap_plugin_note_ports.count` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn count(clap_plugin: *const clap_plugin, is_input: bool) -> u32 {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return 0;
        };

        let Some(note_ports) = wrapper.extensions.get::<NotePorts<P>>() else {
            return 0;
        };

        let direction = if is_input {
            PortDirection::Input
        } else {
            PortDirection::Output
        };

        let plugin = NotePorts::<P>::get(wrapper.plugin.as_ref());

        (note_ports.count)(plugin, direction) as u32
    }

    /// `clap_plugin_note_ports.get` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `clap_note_port_info` must be null or a valid, writable out-param.
    unsafe extern "C" fn get(
        clap_plugin: *const clap_plugin,
        index: u32,
        is_input: bool,
        clap_note_port_info: *mut clap_note_port_info,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return false;
        };

        let Some(note_ports) = wrapper.extensions.get::<NotePorts<P>>() else {
            return false;
        };

        // SAFETY: `clap_note_port_info` is null or a valid out-param per the
        // caller contract; `as_mut` handles null.
        let Some(clap_note_port_info) = (unsafe { clap_note_port_info.as_mut() }) else {
            return false;
        };

        let direction = if is_input {
            PortDirection::Input
        } else {
            PortDirection::Output
        };

        let plugin = NotePorts::<P>::get(wrapper.plugin.as_ref());

        (note_ports.get)(plugin, direction, index as usize)
            .map(|p| {
                let id: ClapId = p.symbol.downgrade().into();

                let mut name = [0; 256];
                for (i, b) in p.name.bytes().take(255).enumerate() {
                    name[i] = b as i8;
                }

                *clap_note_port_info = clap_note_port_info {
                    id: id.get(),
                    supported_dialects: dialect_as_clap(p.supported_dialects),
                    preferred_dialect: dialect_as_clap(p.preferred_dialect),
                    name,
                };
            })
            .is_some()
    }
}

fn dialect_as_clap(dialects: NoteDialects) -> u32 {
    let mut flags = 0;
    if dialects.contains(NoteDialects::CLAP) {
        flags |= CLAP_NOTE_DIALECT_CLAP;
    }
    if dialects.contains(NoteDialects::MIDI) {
        flags |= CLAP_NOTE_DIALECT_MIDI;
    }
    if dialects.contains(NoteDialects::MIDI_MPE) {
        flags |= CLAP_NOTE_DIALECT_MIDI_MPE;
    }
    if dialects.contains(NoteDialects::MIDI2) {
        flags |= CLAP_NOTE_DIALECT_MIDI2;
    }
    flags
}
