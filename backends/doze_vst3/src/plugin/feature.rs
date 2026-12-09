//! Plugin feature → VST3 sub-category strings.

use doze_plugin::plugin::{PluginDescriptor, PluginFeature};

/// VST3 sub-categories, pipe-separated, derived from the plugin's features.
pub(crate) fn sub_categories(descriptor: &PluginDescriptor) -> String {
    let mut parts = Vec::new();
    if descriptor.features.contains(&PluginFeature::Instrument) {
        parts.push("Instrument");
    }
    if descriptor.features.contains(&PluginFeature::Synthesizer) {
        parts.push("Synth");
    }
    if descriptor.features.contains(&PluginFeature::Sampler) {
        parts.push("Sampler");
    }
    if descriptor.features.contains(&PluginFeature::Drum) {
        parts.push("Drum");
    }
    if descriptor.features.contains(&PluginFeature::DrumMachine) {
        parts.push("DrumMachine");
    }
    if parts.is_empty() {
        "Fx".to_string()
    } else {
        parts.join("|")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_categories_map_instrument_features() {
        let descriptor = PluginDescriptor {
            id: "com.example.synth".into(),
            name: "Synth".into(),
            vendor: "Example".into(),
            version: "0.1.0".into(),
            url: None,
            manual_url: None,
            support_url: None,
            description: None,
            features: vec![PluginFeature::Instrument, PluginFeature::Synthesizer],
        };
        assert_eq!(sub_categories(&descriptor), "Instrument|Synth");
    }
}
