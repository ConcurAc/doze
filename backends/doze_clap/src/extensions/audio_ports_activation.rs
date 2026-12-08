use std::{ffi::c_void, marker::PhantomData};

use clap_sys::{
    ext::audio_ports_activation::{
        CLAP_EXT_AUDIO_PORTS_ACTIVATION, clap_plugin_audio_ports_activation,
    },
    plugin::clap_plugin,
};

use doze_common::identifier::WeakIdentifier;
use doze_plugin::{
    extensions::{IntoPayload, PluginAccess, audio_ports::PortDirection, audio_ports_activation::AudioPortsActivation},
    plugin::Plugin,
};

use crate::{
    extensions::{ClapBridge, ClapExtensionDescriptor, ClapExtensions},
    plugin::ClapPluginWrapper,
};

impl<P: Plugin> IntoPayload<ClapBridge> for AudioPortsActivation<P> {
    fn payload() -> ClapExtensions {
        ClapAudioPortsActivation::<P>::CLAP_EXTENSION
    }
}

struct ClapAudioPortsActivation<P: Plugin>(PhantomData<P>);

impl<P: Plugin> ClapAudioPortsActivation<P> {
    const CLAP_EXTENSION: ClapExtensions = &[ClapExtensionDescriptor {
        id: WeakIdentifier::from_cstr(CLAP_EXT_AUDIO_PORTS_ACTIVATION),
        vtable: &clap_plugin_audio_ports_activation {
            can_activate_while_processing: Some(Self::can_activate_while_processing),
            set_active: Some(Self::set_active),
        } as *const _ as *const c_void,
    }];
}

impl<P: Plugin> ClapAudioPortsActivation<P> {
    /// `clap_plugin_audio_ports_activation.can_activate_while_processing`
    /// callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn can_activate_while_processing(clap_plugin: *const clap_plugin) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return false;
        };
        let Some(activation) = wrapper.extensions.get::<AudioPortsActivation<P>>() else {
            return false;
        };
        (activation.can_activate_while_processing)(AudioPortsActivation::<P>::get(
            wrapper.plugin.as_ref(),
        ))
    }

    /// `clap_plugin_audio_ports_activation.set_active` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn set_active(
        clap_plugin: *const clap_plugin,
        is_input: bool,
        port_index: u32,
        is_active: bool,
        sample_size: u32,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(activation) = wrapper.extensions.get::<AudioPortsActivation<P>>() else {
            return false;
        };
        let direction = if is_input {
            PortDirection::Input
        } else {
            PortDirection::Output
        };
        (activation.set_active)(
            AudioPortsActivation::<P>::get_mut(wrapper.plugin.as_mut()),
            direction,
            port_index as usize,
            is_active,
            sample_size,
        )
    }
}
