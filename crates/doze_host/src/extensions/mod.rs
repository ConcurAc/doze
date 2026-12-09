//! Host-provided extensions: services the host exposes to a plugin.
//!
//! Mirror of [`doze_plugin::extensions`], whose items are services the *plugin*
//! exposes to the host. These run the other direction: a loaded plugin queries
//! its host for them. Only the extensions doze actually answers are here; add
//! one when a backend starts serving it.

pub mod log;
pub mod thread_check;

pub use log::{LogLevel, LogSink};
pub use thread_check::{ThreadCheck, ThreadFlags};
