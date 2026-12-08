/// A sample-accurate event carrying an opaque payload and a block-relative offset.
///
/// `E` is unconstrained — the graph does not interpret the payload. The caller's
/// `apply` closure routes it.
#[derive(Debug, Copy, Clone)]
pub struct Event<E: Copy> {
    /// Sample offset within the current block, in `[0, block_size)`.
    pub offset: u32,
    /// Opaque payload; not interpreted by the graph.
    pub payload: E,
}

/// Consumer endpoint of the SPSC event queue.
pub type EventReceiver<'a, E> = heapless::spsc::Consumer<'a, Event<E>>;
/// Producer endpoint of the SPSC event queue.
pub type EventSender<'a, E> = heapless::spsc::Producer<'a, Event<E>>;
