//! Per-plugin class assembly: the component/controller id pair for one definition.

use doze_plugin::factory::plugin::PluginDefinition;
use vst3::Steinberg::TUID;

use crate::{Vst3, plugin::fuid};

/// One plugin's component/controller pair and the definition they are built from.
pub struct Vst3FactoryEntry {
    /// Component class id derived from the plugin descriptor.
    pub component_cid: TUID,
    /// Controller class id derived from the plugin descriptor.
    pub controller_cid: TUID,
    /// The definition used to build component and controller instances.
    pub definition: PluginDefinition<Vst3>,
}

impl Vst3FactoryEntry {
    pub(crate) fn new(definition: PluginDefinition<Vst3>) -> Self {
        Self {
            component_cid: fuid(&definition.descriptor.id, b"component"),
            controller_cid: fuid(&definition.descriptor.id, b"controller"),
            definition,
        }
    }
}
