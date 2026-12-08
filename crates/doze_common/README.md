[![Crates.io](https://img.shields.io/crates/v/doze)](https://crates.io/crates/doze_common)

# doze_common

Shared primitives for the doze crates: audio buffers, sample formats,
identifiers, IO helpers and storage.

`doze_common` is `no_std`-capable. The `alloc` feature enables allocation-backed
buffers and storage; the default `std` feature also enables the collection
re-exports.

## Features

| Feature | Enables |
|---|---|
| `alloc` | `alloc`-backed buffers and storage |
| `std` (default) | `alloc`, `collections` |
| `collections` | `rapidhash` maps/sets and `indexmap` ordered maps/sets |

## Re-exports

### `doze_common::midi`
| Re-exported from | Available as |
|---|---|
| `midi_consts` | `midi` |

### `doze_common::collections`
| Re-exported from | Available as |
|---|---|
| `rapidhash::RapidHashMap` | `HashMap` |
| `rapidhash::RapidHashSet` | `HashSet` |
| `indexmap::IndexMap` | `IndexMap` |
| `indexmap::IndexSet` | `IndexSet` |

## License

Apache License 2.0. See [`LICENSE`](../../LICENSE).
