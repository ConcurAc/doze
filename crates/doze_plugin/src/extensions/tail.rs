use crate::{
    extensions::{Extension, PluginAccess},
    plugin::Plugin,
};

/// Tail length in frames after the last note/input, for correct host
/// freezing and offline rendering.
///
/// CLAP exposes this as `clap.tail`; VST3 has no getter, so the VST3 backend
/// registers the extension but does not expose it.
pub struct Tail<P: Plugin> {
    /// Remaining audible frames after input stops.
    pub get: fn(&P) -> u32,
}

impl<P: Plugin> Extension for Tail<P> {}
impl<P: Plugin> PluginAccess<P> for Tail<P> {}
