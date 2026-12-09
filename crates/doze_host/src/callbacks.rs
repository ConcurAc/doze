//! Host reaction to plugin → host requests.
//!
//! A plugin may ask its host to re-query its surface, wake the audio thread, or
//! run a callback on the main thread. CLAP routes `request_restart`,
//! `request_process` and `request_callback` here; VST3 routes
//! `restartComponent`. Backends forward to an installed [`HostCallbacks`];
//! with no sink installed the requests are dropped.

/// Severity of a plugin log message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    /// Diagnostic detail.
    Debug,
    /// Informational message.
    Info,
    /// Recoverable problem.
    Warn,
    /// Processing failed.
    Error,
    /// Plugin cannot continue.
    Fatal,
}

/// Sink for plugin → host requests, installed per library before instantiation.
///
/// Every method defaults to a no-op so a host that does not care keeps
/// working unchanged; a host that wants param/port/latency re-query implements
/// [`restart`](Self::restart).
pub trait HostCallbacks: Send + Sync {
    /// The plugin's params/audio-ports/latency surface changed; re-query it.
    fn restart(&self) {}

    /// The plugin wants the audio thread to process another block.
    fn process(&self) {}

    /// The plugin wants a main-thread callback.
    fn callback(&self) {}

    /// A plugin log message. `message` is borrowed: copy it if needed.
    ///
    /// May be called from any thread, including the audio thread. Implementations
    /// must not allocate, lock, or block on the audio thread; use a bounded
    /// lock-free queue drained by a non-real-time thread.
    fn log(&self, _level: LogLevel, _message: &std::ffi::CStr) {}
}
