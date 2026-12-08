use crate::{Block, BlockMut};

/// A processing node in a graph. `Graph<T>` itself implements `Node<T>`, so
/// graphs compose into larger graphs.
pub trait Node<T>: Send {
    /// Process `input` into `output`. Both are planar blocks of equal channel
    /// count and frame count. Must not allocate or panic.
    fn process(&mut self, input: Block<'_, T>, output: BlockMut<'_, T>);

    /// Processing latency in samples.
    fn latency(&self) -> usize;
}
