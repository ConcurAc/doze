#![no_std]

//! RT-safe audio graph middleware.
//!
//! [`InnerGraph`] implements [`Node`], so graphs nest and compose with dynamic
//! nodes. Compile once off the audio thread (`InnerGraph::compile`), then
//! `process_block` / `process_events` run allocation-, lock- and panic-free.
//!
//! v1 constraints: DAG only, mono edges. [`InnerGraph`] is single-input/
//! single-output and nests as a [`Node`]; [`InnerGraph::process_io`] exposes
//! multi-input/multi-output (MIMO) routing without leaving the same engine.
//! `process_events` splits blocks at sample-accurate offsets and fires a caller
//! callback; routing an event to a specific node is the caller's job (deferred
//! to the `doze_host` layer).

extern crate alloc;

mod block;
mod edge;
mod event;
mod graph;
mod node;

/// Immutable and mutable planar block views.
pub use block::{Block, BlockMut};
/// Directed connection between two node handles.
pub use edge::Edge;
/// Sample-accurate events and their SPSC queue endpoints.
pub use event::{Event, EventReceiver, EventSender};
/// Graph builder/runner and its storage-backed type aliases.
pub use graph::{CompileError, InnerGraph, heap, stack};
/// The processing-node trait every graph node implements.
pub use node::Node;

/// Common graph types for glob imports.
///
/// `Event` is omitted: `doze_plugin::prelude` exports a different `Event`.
/// Use [`crate::Event`] when working with graph events without the plugin.
pub mod prelude {
    pub use crate::{
        Block, BlockMut, CompileError, Config, Edge, EventReceiver, EventSender, InnerGraph, Node,
    };
}

/// Graph configuration passed to `InnerGraph::compile`.
#[derive(Copy, Clone, Debug)]
pub struct Config {
    /// Maximum frames per process call.
    pub block_size: usize,
    /// Planar channel count, graph-wide.
    pub channels: usize,
}
