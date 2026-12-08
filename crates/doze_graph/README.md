[![Crates.io](https://img.shields.io/crates/v/doze)](https://crates.io/crates/doze_graph)

# doze_graph

RT-safe audio graph middleware.

`doze_graph` provides planar block views, sample-accurate events, and an
`InnerGraph` that compiles once off the audio thread and then processes
allocation-, lock- and panic-free. Graphs implement `Node`, so they nest and
compose with dynamic nodes.

## Overview

```rust
use doze_graph::{Block, BlockMut, Node};

impl Node<f32> for MyNode {
    fn process(&mut self, input: Block<'_, f32>, output: BlockMut<'_, f32>) {
        // real-time safe
    }

    fn latency(&self) -> usize {
        0
    }
}
```

## Constraints

- DAG only, single input / single output, mono edges
- Events are split at sample-accurate offsets; routing is the caller's job

## Status

See [TODO.md](TODO.md) for what is implemented and what is planned.

## License

Apache License 2.0. See [`LICENSE`](../../LICENSE).
