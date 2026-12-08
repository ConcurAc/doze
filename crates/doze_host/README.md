[![Crates.io](https://img.shields.io/crates/v/doze)](https://crates.io/crates/doze_host)

# doze_host

Format-agnostic host for doze plugins.

`doze_host` loads a plugin library once, creates instances, and drives them as
[`doze_graph::Node`]s with zero-copy planar buffers. The format seam is the
`HostApi` trait, implemented by each backend (`doze_clap::Clap`,
`doze_vst3::Vst3`) behind its `host` feature, so this crate stays free of
format-specific code.

## Overview

```rust
use doze_host::prelude::*;

fn make_node<A: HostApi>(path: &Path) -> Result<A::Node, HostError> {
    let library = A::load(path)?;
    let instance = A::instantiate(&library, 48_000.0, 2, 512)?;
    Ok(A::node(instance))
}
```

## What it provides

- `HostApi` — load, instantiate, resolve GUI, and wrap as a node
- `HostError` — load / activation / port validation failures
- `HostGui`, `WindowApi`, `WindowHandle` — host-side window seam

## Status

See [TODO.md](TODO.md) for what is implemented and what is planned.

## License

Apache License 2.0. See [`LICENSE`](../../LICENSE).
