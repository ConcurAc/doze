//! `log`: the plugin may send messages to the host.
//!
//! CLAP serves this as `clap_host_log`; the host forwards to an installed
//! [`LogSink`]. The plugin may log from the audio thread, so the sink must not
//! allocate, lock, or block.

use std::ffi::CStr;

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

/// Sink for plugin log messages.
///
/// Installed once per library. May be called from any thread, including the
/// audio thread; implementations must not allocate, lock, or block there — use
/// a bounded lock-free queue drained by a non-real-time thread.
pub trait LogSink: Send + Sync {
    /// A plugin log message. `message` is borrowed: copy it if needed.
    fn log(&self, _level: LogLevel, _message: &CStr) {}
}
