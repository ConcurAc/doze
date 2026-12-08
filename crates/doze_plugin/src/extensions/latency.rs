use crate::{extensions::{Extension, PluginAccess}, plugin::Plugin};

/// Static processing latency report, in samples.
///
/// Dynamic latency stays on `AudioBuffer::set_latency`. When this extension is
/// not registered the adapter reports zero latency.
pub struct Latency<P: Plugin> {
    /// Query the plugin's static latency in samples.
    pub get: fn(&P) -> u32,
}

impl<P: Plugin> Extension for Latency<P> {}
impl<P: Plugin> PluginAccess<P> for Latency<P> {}

#[cfg(test)]
mod tests {
    use crate::plugin::Plugin;
    use crate::process::{Process, Status};

    struct Dummy {
        called: bool,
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
        fn set_param(&mut self, _: usize, _: f64) -> bool {
            self.called = true;
            true
        }
    }

    struct NoOverride;

    impl Plugin for NoOverride {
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
    fn set_param_default_rejects() {
        assert!(!NoOverride.set_param(0, 1.0));
    }

    #[test]
    fn set_param_override_applies() {
        assert!(Dummy { called: false }.set_param(0, 1.0));
    }

    #[test]
    fn latency_get_reports() {
        let latency = super::Latency::<Dummy> { get: |_| 128 };
        assert_eq!((latency.get)(&Dummy { called: false }), 128);
    }
}
