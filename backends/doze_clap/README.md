[![Crates.io](https://img.shields.io/crates/v/doze)](https://crates.io/crates/doze_clap)

# doze_clap

To export a CLAP plugin, implement `doze_plugin::Entry<doze_clap::Clap>` for a type and pass it to the `doze_clap::export!` macro.

```rust
use doze_plugin::prelude::*;

struct MyEntry;

impl Entry<doze_clap::Clap> for MyEntry {
    fn init(_path: Option<&Path>) -> Option<PluginFactoryBuilder<doze_clap::Clap>> {
        todo!();
    }
}

doze_clap::export!(MyEntry);
```

## Status

See [TODO.md](TODO.md) for what is implemented and what is planned.

## License

Apache License 2.0. See [`LICENSE`](../../LICENSE).
