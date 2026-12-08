use crate::{
    extensions::{Extension, PluginAccess},
    plugin::Plugin,
};

/// Purpose of a state save/load (`clap.state-context`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StateContextType {
    /// Saving/loading a preset.
    Preset,
    /// Duplicating an instance.
    Duplicate,
    /// Saving/loading full project state.
    Project,
}

/// Context-aware state save/load.
///
/// Sits alongside [`State`](super::state::State) so a plugin can emit smaller
/// preset data than full project state. CLAP-only.
pub struct StateContext<P: Plugin> {
    /// Serialize state for `context` by calling `write` with byte slices.
    pub save: fn(&P, &mut dyn FnMut(&[u8]), StateContextType),
    /// Deserialize `data` for `context`; `false` rejects it.
    pub load: fn(&mut P, &[u8], StateContextType) -> bool,
}

impl<P: Plugin> Extension for StateContext<P> {}
impl<P: Plugin> PluginAccess<P> for StateContext<P> {}
