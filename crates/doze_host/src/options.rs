//! Host tuning knobs a consumer may override before instantiating.
//!
//! Set these once on a [`HostApi::Library`](crate::HostApi::Library) via the
//! backend's `set_options`; every instance created afterwards honours them.

/// Parameter-event limits shared by every instance of a library.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct HostOptions {
    /// Capacity of the host↔plugin parameter-event ring, rounded up to a power
    /// of two (minimum 2). Bounds how far automation can queue ahead.
    pub param_queue_capacity: usize,
    /// Maximum parameter events moved into the plugin per process block.
    /// Above `param_queue_capacity` the ring throttles delivery.
    pub param_batch_size: usize,
}

impl Default for HostOptions {
    fn default() -> Self {
        Self {
            param_queue_capacity: 64,
            param_batch_size: 64,
        }
    }
}
