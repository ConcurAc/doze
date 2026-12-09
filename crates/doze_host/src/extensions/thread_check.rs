//! `thread-check`: the plugin asks whether it is on the host's main or audio
//! thread.
//!
//! CLAP serves this as `clap_host_thread_check`. The host tracks the threads
//! behind [`ThreadCheck`]; [`ThreadFlags`] is the default implementation the
//! backends use.

use std::{
    sync::OnceLock,
    thread::{self, ThreadId},
};

/// Answers a plugin's thread-context queries.
pub trait ThreadCheck: Send + Sync {
    /// Whether the calling thread is the host's main thread.
    fn is_main_thread(&self) -> bool;
    /// Whether the calling thread is the host's audio thread.
    fn is_audio_thread(&self) -> bool;
}

/// Default [`ThreadCheck`]: captures the constructing thread as the main
/// thread and records the first thread that renders audio.
pub struct ThreadFlags {
    main: ThreadId,
    audio: OnceLock<ThreadId>,
}

impl ThreadFlags {
    /// Capture the calling thread as the main thread.
    pub fn new() -> Self {
        Self {
            main: thread::current().id(),
            audio: OnceLock::new(),
        }
    }

    /// Record the calling thread as the audio thread. First call wins.
    pub fn mark_audio_thread(&self) {
        let _ = self.audio.set(thread::current().id());
    }
}

impl Default for ThreadFlags {
    fn default() -> Self {
        Self::new()
    }
}

impl ThreadCheck for ThreadFlags {
    fn is_main_thread(&self) -> bool {
        self.main == thread::current().id()
    }

    fn is_audio_thread(&self) -> bool {
        self.audio.get() == Some(&thread::current().id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_main_before_and_after_audio_mark() {
        let flags = ThreadFlags::new();
        assert!(flags.is_main_thread());
        assert!(!flags.is_audio_thread());
        flags.mark_audio_thread();
        assert!(flags.is_audio_thread());
    }
}
