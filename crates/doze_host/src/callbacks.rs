//! Host reaction to plugin → host requests.
//!
//! A plugin may ask its host to re-query its surface, wake the audio thread, or
//! run a callback on the main thread. CLAP routes `request_restart`,
//! `request_process` and `request_callback` here; VST3 routes
//! `restartComponent`. Backends forward to an installed [`HostCallbacks`];
//! with no sink installed the requests are dropped.
//!
//! The `log` host extension lives in [`crate::extensions::log`] and is a
//! supertrait of [`HostCallbacks`], so one installed sink covers both.

use crate::extensions::log::LogSink;

/// Sink for plugin → host requests, installed per library before instantiation.
///
/// Every method defaults to a no-op so a host that does not care keeps
/// working unchanged; a host that wants param/port/latency re-query implements
/// [`restart`](Self::restart).
pub trait HostCallbacks: LogSink + Send + Sync {
    /// The plugin's params/audio-ports/latency surface changed; re-query it.
    fn restart(&self) {}

    /// The plugin wants the audio thread to process another block.
    fn process(&self) {}

    /// The plugin wants a main-thread callback.
    fn callback(&self) {}
}
