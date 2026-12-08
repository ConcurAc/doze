[![Crates.io](https://img.shields.io/crates/v/doze)](https://crates.io/crates/doze)

# Doze

A lightweight Rust framework for building audio plugins. Write plugin logic once and export to any supported format.

Currently supports **CLAP** and **VST3**.

`doze` is a library-only workspace. Binaries, example plugins, and the agent
tooling live in the sibling [`daze`](../daze) repository, which builds on
`doze` via path dependencies.

## Design Goals

- Format-agnostic plugin API: one codebase, multiple targets
- Minimal runtime footprint
- Modular crate ecosystem
- Broad platform support

## Crates

| Crate | Description |
|---|---|
| [`doze`](.) | Facade re-exporting `doze_plugin`, `doze_common`, and enabled backends |
| [`doze_plugin`](crates/doze_plugin) | Format-neutral plugin API |
| [`doze_graph`](crates/doze_graph) | RT-safe audio graph |
| [`doze_host`](crates/doze_host) | Format-neutral host API |
| [`doze_common`](crates/doze_common) | Shared types and utilities |
| [`doze_clap`](backends/doze_clap) | CLAP implementation |
| [`doze_vst3`](backends/doze_vst3) | VST3 implementation |

## Getting Started

Enable the backends you need through `doze`'s features:

```toml
[dependencies]
doze = { version = "0.1", features = ["clap", "vst3"] }
```

Minimal plugin and host examples live in [`daze`](../daze):

```sh
cd ../daze
cargo build -p gain --release
```

CLAP needs the Rust nightly compiler for `min_specialization`. See
[`daze/examples/gain`](../daze/examples/gain) for the minimal plugin.

## Status

Doze is in active early development. The API will change before 1.0.0.
See [TODO.md](TODO.md) for what is implemented and what is planned.

## License

Apache License 2.0. See [`LICENSE`](LICENSE).
