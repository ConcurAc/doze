use std::{ffi::c_void, path::Path, ptr::null, sync::Arc};

use clap_sys::{
    ext::audio_ports::{CLAP_EXT_AUDIO_PORTS, clap_audio_port_info, clap_plugin_audio_ports},
    host::clap_host,
    plugin::clap_plugin,
    string_sizes::CLAP_NAME_SIZE,
};

use doze_host::{HostError, HostParams};

use super::library::{ClapLibrary, HostData, host_config};

/// A loaded, activated CLAP plugin instance.
pub struct ClapInstance {
    pub(crate) inner: Arc<ClapPlugin>,
    pub(crate) channels: usize,
}

// SAFETY: `ClapInstance` only owns handles (plugin pointer, host config) whose
// validity is tied to the owning `Arc<ClapLibrary>`; moving the struct across
// threads does not move the underlying plugin.
unsafe impl Send for ClapInstance {}

/// The plugin object and its host config, refcounted so the `gui`/`params`/
/// `state` handles outlive the instance without dangling.
pub(crate) struct ClapPlugin {
    // Kept alive for the plugin's lifetime; dropped last.
    #[allow(dead_code)]
    library: Arc<ClapLibrary>,
    plugin: *const clap_plugin,
    // Kept alive so the plugin's host callbacks stay valid.
    #[allow(dead_code)]
    host: Box<clap_host>,
    host_data: Box<HostData>,
    active: std::cell::Cell<bool>,
}

// SAFETY: the plugin pointer is valid for the `ClapPlugin`'s lifetime, which is
// shared with the owning `Arc<ClapLibrary>`; all fields are heap-stable.
unsafe impl Send for ClapPlugin {}
unsafe impl Sync for ClapPlugin {}

impl ClapPlugin {
    /// Raw plugin pointer.
    pub(crate) fn plugin(&self) -> *const clap_plugin {
        self.plugin
    }
}

impl Drop for ClapPlugin {
    fn drop(&mut self) {
        // SAFETY: `self.plugin` is a valid, live plugin pointer owned by this
        // value; the lifecycle callbacks are invoked in the required order.
        unsafe {
            let plugin = &*self.plugin;
            if self.active.get() {
                if let Some(stop) = plugin.stop_processing {
                    stop(self.plugin);
                }
                if let Some(deactivate) = plugin.deactivate {
                    deactivate(self.plugin);
                }
            }
            if let Some(destroy) = plugin.destroy {
                destroy(self.plugin);
            }
        }
        // `library` (Arc) is dropped after this, deiniting only when last.
    }
}

impl ClapInstance {
    /// Convenience: load a library and instantiate one plugin from it.
    pub fn load(
        path: &Path,
        sample_rate: f64,
        channels: usize,
        frames: usize,
    ) -> Result<Self, HostError> {
        ClapLibrary::load(path)?.instantiate(sample_rate, channels, frames)
    }

    pub(crate) fn create(
        library: Arc<ClapLibrary>,
        sample_rate: f64,
        channels: usize,
        frames: usize,
    ) -> Result<Self, HostError> {
        if channels == 0 || frames == 0 {
            return Err(HostError::Load("channels and frames must be > 0".into()));
        }
        // SAFETY: `library.factory` is a valid CLAP factory for the library's
        // lifetime (guaranteed by `ClapLibrary`).
        let factory = unsafe { &*library.factory };

        // SAFETY: `get_plugin_count` is a valid factory callback and
        // `library.factory` is the live factory.
        let count =
            unsafe { factory.get_plugin_count.ok_or(HostError::NoPlugin)?(library.factory) };
        if count == 0 {
            return Err(HostError::NoPlugin);
        }
        // SAFETY: `get_plugin_descriptor` is a valid factory callback and
        // `library.factory` is the live factory.
        let descriptor = unsafe {
            factory.get_plugin_descriptor.ok_or(HostError::NoPlugin)?(library.factory, 0)
        };
        if descriptor.is_null() {
            return Err(HostError::NoPlugin);
        }
        // SAFETY: `descriptor` is non-null (checked above) and points to a
        // stable plugin descriptor.
        let desc = unsafe { &*descriptor };

        let host_data = Box::new(HostData::new());
        let host = Box::new(host_config(
            &*host_data as *const HostData as *mut c_void,
        ));
        let create = factory.create_plugin.ok_or(HostError::NoPlugin)?;
        // SAFETY: `create` is the factory callback; `library.factory`, `host`
        // and `desc.id` are all valid for this call.
        let plugin = unsafe { create(library.factory, host.as_ref() as *const clap_host, desc.id) };
        if plugin.is_null() {
            return Err(HostError::NoPlugin);
        }

        let inner = Arc::new(ClapPlugin {
            library,
            plugin,
            host,
            host_data,
            active: std::cell::Cell::new(false),
        });

        Self::validate_ports(inner.plugin(), channels)?;

        // SAFETY: `inner.plugin()` is a valid, live plugin pointer.
        let plugin = unsafe { &*inner.plugin() };
        // SAFETY: `init` is the plugin callback and `inner.plugin()` is valid.
        if !unsafe { plugin.init.ok_or(HostError::Init)?(inner.plugin()) } {
            return Err(HostError::Init);
        }
        let activate = plugin.activate.ok_or(HostError::Activate)?;
        // SAFETY: `activate` is the plugin callback and `inner.plugin()` is
        // valid.
        if !unsafe {
            activate(
                inner.plugin(),
                sample_rate,
                frames as u32,
                frames as u32,
            )
        } {
            return Err(HostError::Activate);
        }
        let start = plugin.start_processing.ok_or(HostError::Activate)?;
        // SAFETY: `start_processing` is the plugin callback and
        // `inner.plugin()` is valid.
        if !unsafe { start(inner.plugin()) } {
            return Err(HostError::Activate);
        }
        inner.active.set(true);
        Ok(Self {
            inner,
            channels,
        })
    }

    fn validate_ports(plugin: *const clap_plugin, channels: usize) -> Result<(), HostError> {
        // SAFETY: `plugin` is a valid, live plugin pointer.
        let plugin_ref = unsafe { &*plugin };
        let get_extension = plugin_ref.get_extension.ok_or(HostError::Ports)?;
        // SAFETY: `get_extension` is the plugin callback, `plugin` is valid,
        // and `CLAP_EXT_AUDIO_PORTS` is a static C string.
        let ext = unsafe { get_extension(plugin, CLAP_EXT_AUDIO_PORTS.as_ptr()) };
        if ext.is_null() {
            return Err(HostError::Ports);
        }
        // SAFETY: a non-null result points to a valid `clap_plugin_audio_ports`
        // vtable.
        let ports = unsafe { &*(ext as *const clap_plugin_audio_ports) };
        let count = ports.count.ok_or(HostError::Ports)?;
        let get = ports.get.ok_or(HostError::Ports)?;

        // SAFETY: `count` is the plugin callback and `plugin` is valid.
        if unsafe { count(plugin, true) } != 1 || unsafe { count(plugin, false) } != 1 {
            return Err(HostError::Ports);
        }

        let mut info = clap_audio_port_info {
            id: 0,
            name: [0; CLAP_NAME_SIZE],
            flags: 0,
            channel_count: 0,
            port_type: null(),
            in_place_pair: 0,
        };
        // SAFETY: `get` is the plugin callback, `plugin` is valid, and
        // `info` is a live out-param.
        if !unsafe { get(plugin, 0, true, &mut info) } {
            return Err(HostError::Ports);
        }
        let input_channels = info.channel_count;
        // SAFETY: `get` is the plugin callback, `plugin` is valid, and
        // `info` is a live out-param.
        if !unsafe { get(plugin, 0, false, &mut info) } {
            return Err(HostError::Ports);
        }
        if info.channel_count != input_channels {
            return Err(HostError::Ports);
        }
        if input_channels as usize != channels {
            return Err(HostError::Channels {
                expected: channels,
                got: input_channels,
            });
        }
        Ok(())
    }

    /// Raw plugin pointer.
    pub fn plugin(&self) -> *const clap_plugin {
        self.inner.plugin()
    }

    /// Tell the host callbacks that this thread is rendering audio.
    pub(crate) fn mark_audio_thread(&self) {
        self.inner.host_data.mark_audio_thread();
    }

    /// Validated channel count.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// The plugin's GUI, if it exposes `clap.gui`.
    pub fn gui(&self) -> Option<super::gui::ClapGui> {
        // SAFETY: `self.inner.plugin()` is a valid, live plugin pointer.
        unsafe { super::gui::plugin_gui(self.inner.clone()) }
    }

    /// The plugin's parameters, if it exposes `clap.params`.
    pub fn params(&self) -> Option<super::params::ClapParams> {
        // SAFETY: `self.inner.plugin()` is a valid, live plugin pointer.
        let params = unsafe { super::params::ClapParams::new(self.inner.clone()) }?;
        (params.count() > 0).then_some(params)
    }

    /// The plugin's state, if it exposes `clap.state`.
    pub fn state(&self) -> Option<super::state::ClapState> {
        // SAFETY: `self.inner.plugin()` is a valid, live plugin pointer.
        unsafe { super::state::ClapState::new(self.inner.clone()) }
    }

    /// Install the sink that receives this instance's GUI requests
    /// (`clap_host_gui` resize/show/hide/close callbacks).
    ///
    /// Call once, before showing the editor. Later calls are ignored.
    pub fn set_gui_host(&self, host: Arc<dyn doze_host::GuiHost>) {
        self.inner.host_data.set_gui_host(host);
    }
}
