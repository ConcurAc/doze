[![Crates.io](https://img.shields.io/crates/v/doze)](https://crates.io/crates/doze)

# Doze

A lightweight Rust framework for building audio plugins. Write plugin logic once and export to any supported format.

Currently supports **CLAP** and **VST3**.

`doze` is a library-only workspace: it ships the crates and backends, not
binaries or example plugins.

## Design Goals

- Format-agnostic plugin API: one codebase, multiple targets
- Minimal runtime footprint
- Modular crate ecosystem
- Broad platform support

## Crates

| Crate                               | Description                                                                                                             |
| ----------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| [`doze`](.)                         | Facade re-exporting `doze_plugin`, `doze_common`, and enabled backends (`doze_graph` and `doze_host` are used directly) |
| [`doze_plugin`](crates/doze_plugin) | Format-neutral plugin API                                                                                               |
| [`doze_graph`](crates/doze_graph)   | RT-safe audio graph                                                                                                     |
| [`doze_host`](crates/doze_host)     | Format-neutral host API                                                                                                 |
| [`doze_common`](crates/doze_common) | Shared types and utilities                                                                                              |
| [`doze_clap`](backends/doze_clap)   | CLAP implementation                                                                                                     |
| [`doze_vst3`](backends/doze_vst3)   | VST3 implementation                                                                                                     |

## Getting Started

Enable the backends you need through `doze`'s features:

```toml
[dependencies]
doze = { version = "0.2", features = ["clap", "vst3"] }
```

## Status

Doze is in active early development. The API will change before 1.0.0.
See [TODO.md](TODO.md) for what is implemented and what is planned.

## License

Apache License 2.0. See [`LICENSE`](LICENSE).
