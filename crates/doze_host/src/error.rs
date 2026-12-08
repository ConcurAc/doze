/// Why loading or wrapping a plugin failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    /// The shared library could not be opened.
    Load(String),
    /// The library is not a plugin of the backend's format, or exposes none.
    Unsupported,
    /// No plugin descriptor is available.
    NoPlugin,
    /// `init` failed.
    Init,
    /// `activate` / `start_processing` failed.
    Activate,
    /// Missing audio-ports extension or not exactly one input + one output port.
    Ports,
    /// Port channel count differs from the graph's channel count.
    Channels {
        /// Graph channel count.
        expected: usize,
        /// Plugin port channel count.
        got: u32,
    },
}
