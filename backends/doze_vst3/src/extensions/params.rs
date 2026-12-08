use std::any::Any;

use doze_plugin::{
    extensions::{
        Extension, IntoPayload, PluginAccess,
        params::{Param, Params},
    },
    plugin::Plugin,
};

use crate::extensions::{Vst3Bridge, Vst3Params, Vst3Payload};

impl<P: Plugin> IntoPayload<Vst3Bridge> for Params<P> {
    fn payload() -> Vst3Payload {
        Vst3Payload::Params(Vst3Params {
            count: count::<P>,
            get: get::<P>,
            set: set::<P>,
        })
    }
}

fn extension<P: Plugin>(ext: &dyn Extension) -> &Params<P> {
    (ext as &dyn Any)
        .downcast_ref::<Params<P>>()
        .expect("VST3 params extension does not match the plugin type")
}

fn count<P: Plugin>(ext: &dyn Extension, plugin: &dyn Plugin) -> usize {
    let params = extension::<P>(ext);
    (params.count)(<Params<P> as PluginAccess<P>>::get(plugin))
}

fn get<'p, P: Plugin>(
    ext: &'p dyn Extension,
    plugin: &'p dyn Plugin,
    index: usize,
) -> Option<&'p Param> {
    let params = extension::<P>(ext);
    (params.get)(<Params<P> as PluginAccess<P>>::get(plugin), index)
}

fn set<P: Plugin>(plugin: &mut dyn Plugin, index: usize, value: f64) -> bool {
    <Params<P> as PluginAccess<P>>::get_mut(plugin).set_param(index, value)
}

#[cfg(test)]
mod tests {
    use doze_plugin::{
        extensions::{
            IntoPayload,
            params::{Param, ParamFlags, ParamGroup, ParamRange, Params},
        },
        plugin::Plugin,
        process::{Process, Status},
    };

    use crate::extensions::{Vst3Bridge, Vst3Payload};

    struct Dummy {
        params: Vec<Param>,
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
        fn set_param(&mut self, index: usize, value: f64) -> bool {
            match self.params.get_mut(index) {
                Some(param) => {
                    param.value.set(value);
                    true
                }
                None => false,
            }
        }
    }

    fn param() -> Param {
        Param {
            symbol: "gain".into(),
            name: "gain".into(),
            group: ParamGroup::default(),
            flags: ParamFlags::empty(),
            value: ParamRange::Continuous {
                min: 0.0,
                max: 10.0,
                default: 0.0,
            }
            .into(),
            value_to_text: |_, _| true,
            text_to_value: |_| None,
        }
    }

    #[test]
    fn erased_seam_reads_and_writes() {
        let mut plugin = Dummy {
            params: vec![param()],
        };
        let extension = Params::<Dummy> {
            count: |plugin| plugin.params.len(),
            get: |plugin, index| plugin.params.get(index),
            flush: |_, _, _| {},
        };

        let payload = <Params<Dummy> as IntoPayload<Vst3Bridge>>::payload();
        let Vst3Payload::Params(params) = payload else {
            panic!("expected params payload");
        };

        assert_eq!((params.count)(&extension, &plugin), 1);
        assert!((params.get)(&extension, &plugin, 0).is_some());
        assert!((params.set)(&mut plugin, 0, 3.0));
        assert_eq!(plugin.params[0].value.get(), 3.0);
    }
}
