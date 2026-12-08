use crate::{
    extensions::{Extension, PluginAccess},
    plugin::Plugin,
};

/// How the host is rendering audio.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RenderMode {
    /// Rendering faster or slower than realtime while playing.
    Realtime,
    /// Rendering as fast as possible (freeze/bounce), off the audio thread.
    Offline,
}

/// Render-mode control (`clap.render`).
///
/// The host advertises whether it is rendering realtime or offline. The plugin
/// may reject a switch by returning `false` from [`Render::set`].
///
/// VST3 delivers the same information per block through `ProcessData`, so the
/// VST3 backend registers this extension without exposing a callback.
pub struct Render<P: Plugin> {
    /// True if the plugin cannot run in a non-realtime thread.
    pub hard_realtime: fn(&P) -> bool,
    /// Switch mode; `false` rejects it.
    pub set: fn(&mut P, RenderMode) -> bool,
}

impl<P: Plugin> Extension for Render<P> {}
impl<P: Plugin> PluginAccess<P> for Render<P> {}
