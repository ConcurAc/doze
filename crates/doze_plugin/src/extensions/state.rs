use crate::{
    extensions::{Extension, PluginAccess},
    plugin::Plugin,
};

/// Persist and restore plugin state as raw bytes.
///
/// The plugin is the single source of the byte format; the adapters only move
/// bytes between it and the host (CLAP `clap.state`, VST3 `IBStream`). Bytes
/// must be host-agnostic and self-describing enough for [`State::load`] to
/// reject foreign or truncated data by returning `false`.
pub struct State<P: Plugin> {
    /// Serialize state by calling `write` with any number of byte slices.
    /// Chunking is allowed; the host concatenates.
    pub save: fn(&P, &mut dyn FnMut(&[u8])),
    /// Deserialize `data`, replacing the plugin's state. `false` rejects
    /// malformed input without crashing.
    pub load: fn(&mut P, &[u8]) -> bool,
}

impl<P: Plugin> Extension for State<P> {}
impl<P: Plugin> PluginAccess<P> for State<P> {}

#[cfg(test)]
mod tests {
    use crate::{
        extensions::Extension,
        plugin::Plugin,
        process::{Process, Status},
    };

    use super::State;

    struct Dummy {
        value: f64,
    }

    impl Plugin for Dummy {
        fn activate(&mut self, _: f64, _: u32, _: u32) -> bool {
            true
        }
        fn start_processing(&mut self) -> bool {
            true
        }
        fn process(&mut self, _: Process) -> Status {
            Status::Continue
        }
    }

    #[test]
    fn state_roundtrips_bytes() {
        let state = State::<Dummy> {
            save: |plugin, write| write(&plugin.value.to_le_bytes()),
            load: |plugin, data| {
                if data.len() != 8 {
                    return false;
                }
                plugin.value = f64::from_le_bytes(data.try_into().unwrap());
                true
            },
        };

        let plugin = Dummy { value: 42.0 };
        let mut bytes = Vec::new();
        (state.save)(&plugin, &mut |chunk| bytes.extend_from_slice(chunk));
        assert_eq!(bytes.len(), 8);

        let mut restored = Dummy { value: 0.0 };
        assert!((state.load)(&mut restored, &bytes));
        assert_eq!(restored.value, 42.0);

        assert!(!(state.load)(&mut restored, &[0u8; 3]));
    }

    #[test]
    fn state_is_an_extension() {
        fn assert_extension<E: Extension>() {}
        assert_extension::<State<Dummy>>();
    }
}
