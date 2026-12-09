//! Minimal no-GUI stereo gain plugin, exported as both CLAP and VST3.

use doze::common::fmt::unit::ParamUnit;
use doze::prelude::*;

/// One stereo-in/stereo-out gain stage with a single dB parameter.
#[derive(Default)]
pub struct GainPlugin {
    input_ports: Vec<AudioPortDescriptor>,
    output_ports: Vec<AudioPortDescriptor>,
    params: Vec<Param>,
}

impl GainPlugin {
    fn handle_events(&mut self, events: &mut dyn Iterator<Item = Event<HostEvent>>) {
        for event in events {
            if let HostEvent::Param(param) = event.event {
                match param {
                    HostParamEvent::Value { index, value, .. } => {
                        self.params[index].value.set(value);
                    }
                    HostParamEvent::Modulate { index, amount, .. } => {
                        self.params[index].value.modulate(amount);
                    }
                }
            }
        }
    }
}

impl Plugin for GainPlugin {
    fn activate(&mut self, _sample_rate: f64, _min_frames: u32, _max_frames: u32) -> bool {
        true
    }

    fn start_processing(&mut self) -> bool {
        true
    }

    fn process(&mut self, state: Process) -> Status {
        let Process {
            audio_inputs,
            audio_outputs,
            events,
            ..
        } = state;
        self.handle_events(events);

        let Some(gain) = self.params.first().map(|p| p.value.get()) else {
            return Status::Continue;
        };

        for port in 0..audio_inputs.count().min(audio_outputs.count()) {
            if let (Ok(input), Ok(mut output)) = (
                audio_inputs.get_f32_buffer(port),
                audio_outputs.get_f32_buffer(port),
            ) {
                apply_gain(&input, &mut output, gain);
            }
            if let (Ok(input), Ok(mut output)) = (
                audio_inputs.get_f64_buffer(port),
                audio_outputs.get_f64_buffer(port),
            ) {
                apply_gain(&input, &mut output, gain);
            }
        }

        Status::Continue
    }

    fn set_param(&mut self, index: usize, value: f64) -> bool {
        let Some(param) = self.params.get_mut(index) else {
            return false;
        };
        param.value.set(value);
        true
    }
}

fn apply_gain<T: Sample>(
    input: &AudioBuffer<'_, T>,
    output: &mut AudioBuffer<'_, T>,
    gain_db: f64,
) {
    let gain: T = f64::powf(10.0, gain_db * 0.05).as_primitive();
    for (reader, writer) in input.iter_reader().zip(output.iter_writer()) {
        if let (Some(reader), Some(writer)) = (reader, writer) {
            io::apply::<T, 128>(reader, writer, |sample| sample * gain);
        }
    }
}

/// Plugin factory entry point shared by the CLAP and VST3 exports.
pub struct GainEntry;

fn factory<A: PluginApi>() -> PluginFactoryBuilder<A>
where
    AudioPorts<GainPlugin>: IntoPayload<A::Extension>,
    Params<GainPlugin>: IntoPayload<A::Extension>,
{
    let definition = PluginBuilder::<A, GainPlugin>::default()
        .set_creator(|| {
            Box::new(GainPlugin {
                input_ports: vec![AudioPortDescriptor {
                    symbol: "in".into(),
                    name: "Input".into(),
                    group: PortGroup::Stereo,
                    flags: AudioPortFlags::IS_MAIN,
                }],
                output_ports: vec![AudioPortDescriptor {
                    symbol: "out".into(),
                    name: "Output".into(),
                    group: PortGroup::Stereo,
                    flags: AudioPortFlags::IS_MAIN,
                }],
                params: vec![Param {
                    symbol: "gain".into(),
                    name: "Gain".into(),
                    group: ParamGroup {
                        symbol: "gain",
                        name: "Gain",
                        prefix: "",
                    },
                    flags: ParamFlags::AUTOMATABLE,
                    value: ParamRange::Continuous {
                        min: -60.0,
                        max: 12.0,
                        default: 0.0,
                    }
                    .into(),
                    value_to_text: |writer, value| {
                        let (value, unit) = ParamUnit::Decibels.scale(value);
                        write!(writer, "{value:.2} {unit}").is_ok()
                    },
                    text_to_value: |text| ParamUnit::Decibels.parse(text),
                }],
            })
        })
        .set_descriptor(PluginDescriptor {
            id: "com.example.gain".into(),
            name: "Gain".into(),
            vendor: "Example".into(),
            version: "0.1.0".into(),
            url: None,
            manual_url: None,
            support_url: None,
            description: Some("Example stereo gain plugin".into()),
            features: vec![PluginFeature::AudioEffect, PluginFeature::Stereo],
        })
        .add_extension(AudioPorts::<GainPlugin> {
            count: |plugin, direction| match direction {
                PortDirection::Input => plugin.input_ports.len(),
                PortDirection::Output => plugin.output_ports.len(),
            },
            get: |plugin, direction, index| match direction {
                PortDirection::Input => plugin.input_ports.get(index),
                PortDirection::Output => plugin.output_ports.get(index),
            },
            in_place_pairs: None,
        })
        .add_extension(Params::<GainPlugin> {
            count: |plugin| plugin.params.len(),
            get: |plugin, index| plugin.params.get(index),
            flush: |plugin, events, _output| plugin.handle_events(events),
        })
        .into();

    PluginFactoryBuilder::new().add_plugin(definition)
}

impl Entry<doze::clap::Clap> for GainEntry {
    fn init(_path: Option<&Path>) -> Option<PluginFactoryBuilder<doze::clap::Clap>> {
        Some(factory())
    }
}

impl Entry<doze::vst3::Vst3> for GainEntry {
    fn init(_path: Option<&Path>) -> Option<PluginFactoryBuilder<doze::vst3::Vst3>> {
        Some(factory())
    }
}

doze::clap::export!(GainEntry);
doze::vst3::export!(GainEntry);
