mod ping_pong;
mod ring;

/// Lock-free audio buffers: [`PingPongBuffer`] (double buffer) and
/// [`RingBuffer`] (single buffer with wrap-around).
pub use self::{ping_pong::PingPongBuffer, ring::RingBuffer};
