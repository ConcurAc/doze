use core::marker::PhantomData;

use alloc::{boxed::Box, vec::Vec};

use doze_common::{
    sample::Sample,
    storage::{LinearStorage, NonLinearStorage},
};

use crate::{
    block::{Block, BlockMut},
    edge::Edge,
    node::Node,
};

/// One step in the compiled order: a node handle plus the order-indices of its
/// predecessors (whose output buffers are summed into this node's input).
struct Step<H> {
    node: H,
    inputs: Vec<usize>,
}

/// Compiled, frozen execution plan. Index into `inputs`/`outputs` by order-index.
struct Plan<T, H> {
    order: Vec<Step<H>>,
    inputs: Vec<Box<[T]>>,
    outputs: Vec<Box<[T]>>,
    block_size: usize,
    channels: usize,
    sources: Vec<usize>,
    sinks: Vec<usize>,
    latency: usize,
}

/// Why [`InnerGraph::compile`] failed.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum CompileError {
    /// No nodes.
    Empty,
    /// `block_size` or `channels` was zero.
    InvalidConfig,
    /// The topology contains a cycle.
    Cycle,
    /// No node has zero inputs.
    NoSource,
    /// No node has zero outputs.
    NoSink,
}

/// Storage-agnostic compiled audio graph. Build it, call [`compile`](Self::compile)
/// once, then run block- or event-accurate processing on the audio thread.
pub struct InnerGraph<T, NodeStorage, EdgeStorage>
where
    NodeStorage: NonLinearStorage<Box<dyn Node<T>>>,
    EdgeStorage: LinearStorage<Edge<NodeStorage::Handle>, Handle = usize>, {
    nodes: NodeStorage,
    edges: EdgeStorage,
    handles: Vec<NodeStorage::Handle>,
    plan: Option<Plan<T, NodeStorage::Handle>>,

    _sample: PhantomData<T>,
}

impl<T, NodeStorage, EdgeStorage> Default for InnerGraph<T, NodeStorage, EdgeStorage>
where
    NodeStorage: Default + NonLinearStorage<Box<dyn Node<T>>>,
    EdgeStorage: Default + LinearStorage<Edge<NodeStorage::Handle>, Handle = usize>,
{
    fn default() -> Self {
        Self {
            nodes: NodeStorage::default(),
            edges: EdgeStorage::default(),
            handles: Vec::new(),
            plan: None,

            _sample: PhantomData,
        }
    }
}

impl<T, NodeStorage, EdgeStorage> InnerGraph<T, NodeStorage, EdgeStorage>
where
    NodeStorage: NonLinearStorage<Box<dyn Node<T>>>,
    EdgeStorage: LinearStorage<Edge<NodeStorage::Handle>, Handle = usize>,
{
    /// Insert a boxed node, returning its handle, or the node back on failure.
    pub fn add_node(
        &mut self,
        node: Box<dyn Node<T>>,
    ) -> Result<NodeStorage::Handle, Box<dyn Node<T>>>
    where
        NodeStorage::Handle: Copy, {
        let handle = self.nodes.insert(node)?;
        self.handles.push(handle);
        self.plan = None;
        Ok(handle)
    }

    /// Remove a node by handle, also dropping every edge touching it.
    pub fn remove_node(&mut self, handle: NodeStorage::Handle) -> Option<Box<dyn Node<T>>>
    where
        NodeStorage::Handle: Copy + PartialEq, {
        let removed = self.nodes.remove(handle)?;
        self.handles.retain(|h| *h != handle);

        let mut kept: Vec<Edge<NodeStorage::Handle>> = Vec::new();
        while let Some(edge) = self.edges.pop() {
            if edge.from != handle && edge.to != handle {
                kept.push(edge);
            }
        }
        for edge in kept {
            let _ = self.edges.push(edge);
        }

        self.plan = None;
        Some(removed)
    }

    /// Add an edge `from -> to` if both handles are present; otherwise return
    /// the rejected edge.
    pub fn connect(
        &mut self,
        from: NodeStorage::Handle,
        to: NodeStorage::Handle,
    ) -> Result<(), Edge<NodeStorage::Handle>>
    where
        NodeStorage::Handle: Copy, {
        if self.nodes.get(from).is_none() || self.nodes.get(to).is_none() {
            return Err(Edge { from, to });
        }
        self.plan = None;
        self.edges.push(Edge { from, to })
    }

    /// Remove the edge `from -> to` if present. Returns whether one was removed.
    pub fn disconnect(&mut self, from: NodeStorage::Handle, to: NodeStorage::Handle) -> bool
    where
        NodeStorage::Handle: PartialEq, {
        let len = self.edges.len();
        for index in 0..len {
            let matches = matches!(
                self.edges.get(index),
                Some(Edge { from: f, to: t }) if *f == from && *t == to
            );
            if !matches {
                continue;
            }
            if index + 1 == len {
                self.edges.pop();
            } else if let Some(last) = self.edges.pop() {
                if let Some(slot) = self.edges.get_mut(index) {
                    *slot = last;
                }
            }
            self.plan = None;
            return true;
        }
        false
    }

    /// Borrow a node mutably by handle.
    pub fn node_mut(&mut self, handle: NodeStorage::Handle) -> Option<&mut dyn Node<T>> {
        let node = self.nodes.get_mut(handle)?;
        Some(&mut **node)
    }

    /// Number of nodes.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Number of edges.
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// Whether the node storage is full.
    pub fn is_full(&self) -> bool {
        self.nodes.is_full()
    }

    /// Whether a plan has been compiled.
    pub fn is_compiled(&self) -> bool {
        self.plan.is_some()
    }

    /// Total graph latency in samples, or `0` before compilation.
    pub fn latency(&self) -> usize {
        self.plan.as_ref().map_or(0, |plan| plan.latency)
    }
}

impl<T, NodeStorage, EdgeStorage> InnerGraph<T, NodeStorage, EdgeStorage>
where
    T: Sample,
    NodeStorage: NonLinearStorage<Box<dyn Node<T>>>,
    EdgeStorage: LinearStorage<Edge<NodeStorage::Handle>, Handle = usize>,
    NodeStorage::Handle: Copy + PartialEq,
{
    /// Topologically sort the graph, validate it (DAG) and allocate the
    /// per-node planar buffers. Multiple sources/sinks are allowed: they are
    /// external buses for [`process_io`](Self::process_io); the SISO
    /// convenience methods use the first of each. Not RT-safe — call off the
    /// audio thread.
    pub fn compile(&mut self, config: crate::Config) -> Result<(), CompileError> {
        let count = self.handles.len();
        if count == 0 {
            return Err(CompileError::Empty);
        }
        let block_size = config.block_size;
        let channels = config.channels;
        if block_size == 0 || channels == 0 {
            return Err(CompileError::InvalidConfig);
        }

        let mut indegree = Vec::<usize>::new();
        let mut outdegree = Vec::<usize>::new();
        let mut preds = Vec::<Vec<usize>>::new();
        let mut succs = Vec::<Vec<usize>>::new();
        for _ in 0..count {
            indegree.push(0);
            outdegree.push(0);
            preds.push(Vec::new());
            succs.push(Vec::new());
        }

        for e in 0..self.edges.len() {
            let Some(edge) = self.edges.get(e).copied() else {
                continue;
            };
            let from = self.handles.iter().position(|h| *h == edge.from);
            let to = self.handles.iter().position(|h| *h == edge.to);
            if let (Some(from), Some(to)) = (from, to) {
                preds[to].push(from);
                succs[from].push(to);
                indegree[to] += 1;
                outdegree[from] += 1;
            }
        }

        // Kahn topological sort.
        let mut remaining = indegree.clone();
        let mut queue: Vec<usize> = (0..count).filter(|&i| remaining[i] == 0).collect();
        let mut topo: Vec<usize> = Vec::with_capacity(count);
        let mut cursor = 0;
        while cursor < queue.len() {
            let node = queue[cursor];
            cursor += 1;
            topo.push(node);
            for &next in &succs[node] {
                remaining[next] -= 1;
                if remaining[next] == 0 {
                    queue.push(next);
                }
            }
        }
        if topo.len() != count {
            return Err(CompileError::Cycle);
        }

        let sources: Vec<usize> = (0..count).filter(|&i| indegree[i] == 0).collect();
        let sinks: Vec<usize> = (0..count).filter(|&i| outdegree[i] == 0).collect();
        if sources.is_empty() {
            return Err(CompileError::NoSource);
        }
        if sinks.is_empty() {
            return Err(CompileError::NoSink);
        }

        let mut position = Vec::<usize>::new();
        for _ in 0..count {
            position.push(0);
        }
        for (order_index, &node_index) in topo.iter().enumerate() {
            position[node_index] = order_index;
        }
        let source_positions: Vec<usize> = sources.iter().map(|&s| position[s]).collect();
        let sink_positions: Vec<usize> = sinks.iter().map(|&s| position[s]).collect();

        let mut order = Vec::with_capacity(count);
        for &node_index in &topo {
            let inputs = preds[node_index].iter().map(|&p| position[p]).collect();
            order.push(Step {
                node: self.handles[node_index],
                inputs,
            });
        }

        let mut dist = Vec::<usize>::new();
        for _ in 0..count {
            dist.push(0);
        }
        for &node_index in &topo {
            let node_latency = self
                .nodes
                .get(self.handles[node_index])
                .map_or(0, |node| node.latency());
            let upstream = preds[node_index]
                .iter()
                .map(|&p| dist[p])
                .max()
                .unwrap_or(0);
            dist[node_index] = upstream + node_latency;
        }
        let latency = sinks.iter().map(|&s| dist[s]).max().unwrap_or(0);

        let width = channels * block_size;
        let mut inputs = Vec::with_capacity(count);
        let mut outputs = Vec::with_capacity(count);
        for _ in 0..count {
            inputs.push(zeroed_block::<T>(width));
            outputs.push(zeroed_block::<T>(width));
        }

        self.plan = Some(Plan {
            order,
            inputs,
            outputs,
            block_size,
            channels,
            sources: source_positions,
            sinks: sink_positions,
            latency,
        });
        Ok(())
    }

    /// Process one planar block (`channels * frames` samples), SISO path:
    /// first source bus in, first sink bus out. Allocation-free, panic-free
    /// (asserts in debug only). Sub-blocks of any length are allowed.
    pub fn process_block(&mut self, input: &[T], output: &mut [T]) {
        let Some(plan) = self.plan.as_ref() else {
            debug_assert!(false, "process_block on uncompiled graph");
            return;
        };
        let (channels, block_size) = (plan.channels, plan.block_size);
        let frames = (input.len().min(output.len()) / channels).min(block_size);
        if frames == 0 {
            return;
        }
        let need = channels * frames;
        let Some(input) = Block::new(&input[..need], channels, frames) else {
            return;
        };
        let Some(output) = BlockMut::new(&mut output[..need], channels, frames) else {
            return;
        };
        self.process_range(input, output);
    }

    /// Process multiple external buses (MIMO). `inputs[i]` feeds source `i`;
    /// extra sources get silence (generators). `outputs[i]` receives sink `i`;
    /// extra sinks are dropped (taps). Allocation-free after [`compile`](Self::compile).
    pub fn process_io(&mut self, inputs: &[Block<'_, T>], outputs: &mut [BlockMut<'_, T>]) {
        let block_size = match self.plan.as_ref() {
            Some(plan) => plan.block_size,
            None => {
                debug_assert!(false, "process_io on uncompiled graph");
                return;
            }
        };
        let frames = inputs
            .iter()
            .map(Block::frames)
            .min()
            .unwrap_or(block_size)
            .min(block_size)
            .min(
                outputs
                    .iter()
                    .map(BlockMut::frames)
                    .min()
                    .unwrap_or(block_size),
            );
        if frames == 0 {
            return;
        }

        {
            let Some(plan) = self.plan.as_mut() else {
                return;
            };
            let channels = plan.channels;
            for (i, &pos) in plan.sources.iter().enumerate() {
                fill_plan_block(
                    &mut plan.inputs[pos],
                    inputs.get(i),
                    channels,
                    block_size,
                    frames,
                );
            }
        }

        self.run_nodes(frames);

        let Some(plan) = self.plan.as_ref() else {
            return;
        };
        let (channels, block_size) = (plan.channels, plan.block_size);
        for (i, &pos) in plan.sinks.iter().enumerate() {
            let Some(dst_block) = outputs.get_mut(i) else {
                continue;
            };
            for c in 0..channels {
                let Some(dst) = dst_block.channel_mut(c) else {
                    continue;
                };
                let base = c * block_size;
                dst[..frames].copy_from_slice(&plan.outputs[pos][base..base + frames]);
            }
        }
    }

    /// Process a planar block view in place, leaving the result in `output`.
    /// SISO: feeds the first source and copies the first sink.
    fn process_range(&mut self, input: Block<'_, T>, output: BlockMut<'_, T>) {
        let (channels, block_size) = match self.plan.as_ref() {
            Some(plan) => (plan.channels, plan.block_size),
            None => {
                debug_assert!(false, "process on uncompiled graph");
                return;
            }
        };
        if input.channels() < channels || output.channels() < channels {
            debug_assert!(false, "channel count mismatch");
            return;
        }
        let frames = input.frames().min(output.frames()).min(block_size);
        if frames == 0 {
            return;
        }

        {
            let Some(plan) = self.plan.as_mut() else {
                return;
            };
            let channels = plan.channels;
            for (i, &pos) in plan.sources.iter().enumerate() {
                let src = (i == 0).then_some(&input);
                fill_plan_block(&mut plan.inputs[pos], src, channels, block_size, frames);
            }
        }

        self.run_nodes(frames);

        let Some(plan) = self.plan.as_ref() else {
            return;
        };
        let (channels, block_size) = (plan.channels, plan.block_size);
        let Some(&sink) = plan.sinks.first() else {
            return;
        };
        let mut output = output;
        for c in 0..channels {
            let Some(dst) = output.channel_mut(c) else {
                continue;
            };
            let base = c * block_size;
            dst[..frames].copy_from_slice(&plan.outputs[sink][base..base + frames]);
        }
    }

    /// Run every order step over `[0, frames)` of the plan buffers. Assumes the
    /// source input buffers are already filled. Leaves each sink's result in its
    /// output buffer.
    fn run_nodes(&mut self, frames: usize) {
        let Self { nodes, plan, .. } = self;
        let Some(plan) = plan.as_mut() else {
            return;
        };
        let channels = plan.channels;
        let block_size = plan.block_size;
        let order = &plan.order;
        let inputs = &mut plan.inputs;
        let outputs = &mut plan.outputs;

        for order_index in 0..order.len() {
            if let Some((&first, rest)) = order[order_index].inputs.split_first() {
                // Sum every predecessor into this node's input buffer. Sources
                // have no predecessors and keep whatever was loaded externally.
                for c in 0..channels {
                    let base = c * block_size;
                    inputs[order_index][base..base + frames]
                        .copy_from_slice(&outputs[first][base..base + frames]);
                    for &pred in rest {
                        for s in 0..frames {
                            inputs[order_index][base + s] += outputs[pred][base + s];
                        }
                    }
                }
            }

            let Some(in_block) = Block::new(&inputs[order_index], channels, block_size) else {
                continue;
            };
            let Some(mut out_block) =
                BlockMut::new(&mut outputs[order_index], channels, block_size)
            else {
                continue;
            };
            let (Some(in_block), Some(out_block)) =
                (in_block.range(0, frames), out_block.range_mut(0, frames))
            else {
                continue;
            };
            if let Some(node) = nodes.get_mut(order[order_index].node) {
                node.process(in_block, out_block);
            }
        }
    }

    /// Sample-accurate processing: split the block at each event offset, run the
    /// audio sub-blocks (zero-copy planar ranges), and fire `apply(event)` at
    /// each boundary. Routing an event to a specific node is the caller's job.
    pub fn process_events<E: Copy>(
        &mut self,
        input: &[T],
        output: &mut [T],
        events: &[crate::Event<E>],
        apply: &mut impl FnMut(crate::Event<E>),
    ) {
        let (channels, block_size) = match self.plan.as_ref() {
            Some(plan) => (plan.channels, plan.block_size),
            None => return,
        };
        let total = (input.len().min(output.len()) / channels).min(block_size);
        if total == 0 {
            return;
        }
        let need = channels * total;
        let Some(in_block) = Block::new(&input[..need], channels, total) else {
            return;
        };
        let Some(mut out_block) = BlockMut::new(&mut output[..need], channels, total) else {
            return;
        };

        let mut cursor = 0;
        for &event in events {
            let offset = event.offset as usize;
            if offset >= total {
                continue;
            }
            if offset > cursor {
                if let (Some(i), Some(o)) = (
                    in_block.range(cursor, offset),
                    out_block.range_mut(cursor, offset),
                ) {
                    self.process_range(i, o);
                }
                cursor = offset;
            }
            apply(event);
        }
        if cursor < total {
            if let (Some(i), Some(o)) = (
                in_block.range(cursor, total),
                out_block.range_mut(cursor, total),
            ) {
                self.process_range(i, o);
            }
        }
    }
}

impl<T, NodeStorage, EdgeStorage> Node<T> for InnerGraph<T, NodeStorage, EdgeStorage>
where
    T: Sample + Send,
    NodeStorage: NonLinearStorage<Box<dyn Node<T>>> + Send,
    EdgeStorage: LinearStorage<Edge<NodeStorage::Handle>, Handle = usize> + Send,
    NodeStorage::Handle: Copy + PartialEq + Send,
{
    fn process(&mut self, input: Block<'_, T>, output: BlockMut<'_, T>) {
        self.process_range(input, output);
    }

    fn latency(&self) -> usize {
        self.plan.as_ref().map_or(0, |plan| plan.latency)
    }
}

/// Copy an optional external block into a plan buffer, zero-filling when
/// absent so generator sources start silent.
fn fill_plan_block<T: Sample>(
    buf: &mut [T],
    input: Option<&Block<'_, T>>,
    channels: usize,
    block_size: usize,
    frames: usize,
) {
    for c in 0..channels {
        let base = c * block_size;
        match input.and_then(|b| b.channel(c)) {
            Some(ch) => buf[base..base + frames].copy_from_slice(&ch[..frames]),
            None => buf[base..base + frames].fill(T::zeroed()),
        }
    }
}

fn zeroed_block<T: Sample>(len: usize) -> Box<[T]> {
    let mut block: Vec<T> = Vec::with_capacity(len);
    block.resize(len, T::zeroed());
    block.into_boxed_slice()
}

/// Fixed-capacity graph: arena node storage plus a heapless edge list.
pub mod stack {
    use super::*;

    use doze_common::storage::{Arena, ArenaHandle};

    /// Stack-allocated graph with `N` node slots and `E` edge slots.
    pub type Graph<T, const N: usize, const E: usize> =
        InnerGraph<T, Arena<Box<dyn Node<T>>, N>, heapless::Vec<Edge<ArenaHandle>, E>>;
}

/// Heap-allocated graph: arena node storage plus a `Vec` edge list.
pub mod heap {
    use super::*;

    use doze_common::storage::alloc::{Arena, ArenaHandle};

    /// Heap-allocated graph with unbounded nodes and edges.
    pub type Graph<T> =
        InnerGraph<T, Arena<Box<dyn Node<T>>>, ::alloc::vec::Vec<Edge<ArenaHandle>>>;
}

#[cfg(test)]
mod tests {
    use super::{CompileError, stack};
    use crate::{Block, BlockMut, Config, node::Node};
    use alloc::boxed::Box;

    struct Gain {
        scale: f32,
        latency: usize,
    }

    impl Gain {
        fn new(scale: f32, latency: usize) -> Box<dyn Node<f32>> {
            Box::new(Self { scale, latency })
        }
    }

    impl Node<f32> for Gain {
        fn process(&mut self, input: crate::Block<f32>, mut output: crate::BlockMut<f32>) {
            for (i, o) in input.iter().zip(output.iter_mut()) {
                for (x, y) in i.iter().zip(o.iter_mut()) {
                    *y = *x * self.scale;
                }
            }
        }
        fn latency(&self) -> usize {
            self.latency
        }
    }

    fn graph() -> stack::Graph<f32, 8, 8> {
        stack::Graph::<f32, 8, 8>::default()
    }

    #[test]
    fn topology_smoke() {
        let mut graph = graph();
        let a = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        let b = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        assert_eq!(graph.node_count(), 2);

        graph.connect(a, b).unwrap();
        assert_eq!(graph.edge_count(), 1);

        assert!(graph.disconnect(a, b));
        assert_eq!(graph.edge_count(), 0);
    }

    #[test]
    fn connect_rejects_missing_handle() {
        let mut graph = graph();
        let a = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        let ghost = {
            let g = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
            graph.remove_node(g).unwrap();
            g
        };
        assert!(graph.connect(a, ghost).is_err());
        assert_eq!(graph.edge_count(), 0);
    }

    #[test]
    fn chain_applies_both_gains() {
        let mut graph = graph();
        let a = graph.add_node(Gain::new(2.0, 5)).ok().unwrap();
        let b = graph.add_node(Gain::new(3.0, 7)).ok().unwrap();
        graph.connect(a, b).unwrap();
        graph
            .compile(Config {
                block_size: 8,
                channels: 1,
            })
            .unwrap();
        assert_eq!(graph.latency(), 12);

        let input = [1.0f32; 8];
        let mut output = [0.0f32; 8];
        graph.process_block(&input, &mut output);
        for sample in output {
            assert!((sample - 6.0).abs() < 1e-6, "got {sample}");
        }
    }

    #[test]
    fn diamond_fans_in_by_summing() {
        // src(1.0) -> a(2.0), src -> b(3.0), a + b -> sink
        let mut graph = graph();
        let src = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        let a = graph.add_node(Gain::new(2.0, 0)).ok().unwrap();
        let b = graph.add_node(Gain::new(3.0, 0)).ok().unwrap();
        let sink = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        graph.connect(src, a).unwrap();
        graph.connect(src, b).unwrap();
        graph.connect(a, sink).unwrap();
        graph.connect(b, sink).unwrap();
        graph
            .compile(Config {
                block_size: 8,
                channels: 1,
            })
            .unwrap();

        let input = [1.0f32; 8];
        let mut output = [0.0f32; 8];
        graph.process_block(&input, &mut output);
        for sample in output {
            assert!((sample - 5.0).abs() < 1e-6, "got {sample}");
        }
    }

    #[test]
    fn cycle_is_rejected() {
        let mut graph = graph();
        let a = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        let b = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        graph.connect(a, b).unwrap();
        graph.connect(b, a).unwrap();
        assert_eq!(
            graph.compile(Config {
                block_size: 8,
                channels: 1
            }),
            Err(CompileError::Cycle)
        );
    }

    #[test]
    fn process_io_mixes_multiple_sources_into_one_sink() {
        let mut graph = graph();
        let a = graph.add_node(Gain::new(2.0, 0)).ok().unwrap();
        let b = graph.add_node(Gain::new(3.0, 0)).ok().unwrap();
        let sink = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        graph.connect(a, sink).unwrap();
        graph.connect(b, sink).unwrap();
        graph
            .compile(Config {
                block_size: 4,
                channels: 1,
            })
            .unwrap();

        let ia = [1.0f32; 4];
        let ib = [2.0f32; 4];
        let mut out = [0.0f32; 4];
        let inputs = [
            Block::new(&ia, 1, 4).unwrap(),
            Block::new(&ib, 1, 4).unwrap(),
        ];
        let mut outputs = [BlockMut::new(&mut out, 1, 4).unwrap()];
        graph.process_io(&inputs, &mut outputs);
        assert_eq!(out, [8.0; 4]); // 1*2 + 2*3
    }

    #[test]
    fn process_io_routes_one_source_to_multiple_sinks() {
        let mut graph = graph();
        let src = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        let left = graph.add_node(Gain::new(2.0, 0)).ok().unwrap();
        let right = graph.add_node(Gain::new(3.0, 0)).ok().unwrap();
        graph.connect(src, left).unwrap();
        graph.connect(src, right).unwrap();
        graph
            .compile(Config {
                block_size: 4,
                channels: 1,
            })
            .unwrap();

        let input = [1.0f32; 4];
        let mut l = [0.0f32; 4];
        let mut r = [0.0f32; 4];
        let inputs = [Block::new(&input, 1, 4).unwrap()];
        let mut outputs = [
            BlockMut::new(&mut l, 1, 4).unwrap(),
            BlockMut::new(&mut r, 1, 4).unwrap(),
        ];
        graph.process_io(&inputs, &mut outputs);
        assert_eq!(l, [2.0; 4]);
        assert_eq!(r, [3.0; 4]);
    }

    #[test]
    fn latency_is_max_over_sinks() {
        let mut graph = graph();
        let src = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        let a = graph.add_node(Gain::new(1.0, 5)).ok().unwrap();
        let b = graph.add_node(Gain::new(1.0, 7)).ok().unwrap();
        graph.connect(src, a).unwrap();
        graph.connect(src, b).unwrap();
        graph
            .compile(Config {
                block_size: 4,
                channels: 1,
            })
            .unwrap();
        assert_eq!(graph.latency(), 7);
    }

    #[test]
    fn events_fire_at_sample_offsets() {
        let mut graph = graph();
        let _ = graph.add_node(Gain::new(2.0, 0)).ok().unwrap();
        graph
            .compile(Config {
                block_size: 32,
                channels: 1,
            })
            .unwrap();

        let input = [1.0f32; 32];
        let mut output = [0.0f32; 32];
        let events = [
            crate::Event {
                offset: 8,
                payload: 'a',
            },
            crate::Event {
                offset: 16,
                payload: 'b',
            },
        ];

        let mut seen = [(0u32, ' '); 2];
        let mut count = 0;
        graph.process_events(&input, &mut output, &events, &mut |event| {
            seen[count] = (event.offset, event.payload);
            count += 1;
        });

        assert_eq!(count, 2);
        assert_eq!(seen, [(8, 'a'), (16, 'b')]);
        for sample in output {
            assert!((sample - 2.0).abs() < 1e-6, "got {sample}");
        }
    }

    #[test]
    fn nested_graph_is_a_node() {
        // inner: 2.0 * 3.0 = 6.0, latency 1 + 1 = 2
        let mut inner = stack::Graph::<f32, 4, 4>::default();
        let ia = inner.add_node(Gain::new(2.0, 1)).ok().unwrap();
        let ib = inner.add_node(Gain::new(3.0, 1)).ok().unwrap();
        inner.connect(ia, ib).unwrap();
        inner
            .compile(Config {
                block_size: 8,
                channels: 1,
            })
            .unwrap();

        // outer: inner -> *0.5 = 3.0
        let mut outer = stack::Graph::<f32, 4, 4>::default();
        let inner_node = outer.add_node(Box::new(inner)).ok().unwrap();
        let tail = outer.add_node(Gain::new(0.5, 0)).ok().unwrap();
        outer.connect(inner_node, tail).unwrap();
        outer
            .compile(Config {
                block_size: 8,
                channels: 1,
            })
            .unwrap();
        assert_eq!(outer.latency(), 2);

        let input = [1.0f32; 8];
        let mut output = [0.0f32; 8];
        outer.process_block(&input, &mut output);
        for sample in output {
            assert!((sample - 3.0).abs() < 1e-6, "got {sample}");
        }
    }

    #[test]
    fn stereo_gain_scales_both_channels() {
        let mut graph = graph();
        let _ = graph.add_node(Gain::new(2.0, 0)).ok().unwrap();
        graph
            .compile(Config {
                block_size: 4,
                channels: 2,
            })
            .unwrap();

        let input = [1., 2., 3., 4., 5., 6., 7., 8.];
        let mut output = [0.0f32; 8];
        graph.process_block(&input, &mut output);
        assert_eq!(output, [2., 4., 6., 8., 10., 12., 14., 16.]);
    }

    #[test]
    fn stereo_diamond_sums_per_channel() {
        let mut graph = graph();
        let src = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        let a = graph.add_node(Gain::new(2.0, 0)).ok().unwrap();
        let b = graph.add_node(Gain::new(3.0, 0)).ok().unwrap();
        let sink = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        graph.connect(src, a).unwrap();
        graph.connect(src, b).unwrap();
        graph.connect(a, sink).unwrap();
        graph.connect(b, sink).unwrap();
        graph
            .compile(Config {
                block_size: 4,
                channels: 2,
            })
            .unwrap();

        let input = [1., 1., 1., 1., 10., 10., 10., 10.];
        let mut output = [0.0f32; 8];
        graph.process_block(&input, &mut output);
        assert_eq!(output, [5., 5., 5., 5., 50., 50., 50., 50.]);
    }

    #[test]
    fn stereo_events_match_full_block() {
        let build = || {
            let mut g = graph();
            let _ = g.add_node(Gain::new(2.0, 0)).ok().unwrap();
            g.compile(Config {
                block_size: 8,
                channels: 2,
            })
            .unwrap();
            g
        };
        let input = [
            1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11., 12., 13., 14., 15., 16.,
        ];

        let mut full = [0.0f32; 16];
        build().process_block(&input, &mut full);

        let mut split = [0.0f32; 16];
        let events = [
            crate::Event {
                offset: 2,
                payload: 'a',
            },
            crate::Event {
                offset: 5,
                payload: 'b',
            },
        ];
        let mut fired = 0;
        build().process_events(&input, &mut split, &events, &mut |_| fired += 1);

        assert_eq!(fired, 2);
        assert_eq!(split, full);
    }

    #[test]
    fn zero_channels_is_rejected() {
        let mut graph = graph();
        let _ = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        assert_eq!(
            graph.compile(Config {
                block_size: 4,
                channels: 0
            }),
            Err(CompileError::InvalidConfig)
        );
    }

    #[test]
    fn process_clamps_oversized_block_to_compiled_size() {
        // Nested graphs can hand a child a block larger than its compile size;
        // `Node::process` must clamp instead of indexing past the plan buffers.
        let mut graph = graph();
        let _ = graph.add_node(Gain::new(1.0, 0)).ok().unwrap();
        graph
            .compile(Config {
                block_size: 4,
                channels: 1,
            })
            .unwrap();

        let input = [1.0f32; 8];
        let mut output = [0.0f32; 8];
        graph.process(
            crate::Block::new(&input, 1, 8).unwrap(),
            crate::BlockMut::new(&mut output, 1, 8).unwrap(),
        );
        assert_eq!(&output[..4], &[1.0; 4]);
        assert_eq!(&output[4..], &[0.0; 4]);
    }
}
