[![Crates.io](https://img.shields.io/crates/v/doze)](https://crates.io/crates/doze_vst3)

# doze_vst3

VST3 backend for the doze plugin framework.

Implement `doze_plugin::Entry<doze_vst3::Vst3>` and pass it to the
`doze_vst3::export!` macro to export a VST3 plugin.

```rust
use doze_plugin::prelude::*;

struct MyEntry;

impl Entry<doze_vst3::Vst3> for MyEntry {
    fn init(_path: Option<&Path>) -> Option<PluginFactoryBuilder<doze_vst3::Vst3>> {
        todo!();
    }
}

doze_vst3::export!(MyEntry);
```

VST3 requires a bundle layout, so copy the built cdylib into it (the file name
must match the bundle):

```sh
mkdir -p target/release/Gain.vst3/Contents/x86_64-linux
cp target/release/libgain.so target/release/Gain.vst3/Contents/x86_64-linux/Gain.so
```

## Hosting

Enable `features = ["host"]` to load and drive VST3 plugins through
`doze_host::HostApi` (`doze_vst3::Vst3` implements it).

## Status

See [TODO.md](TODO.md) for what is implemented and what is planned.

## License

Apache License 2.0. See [`LICENSE`](../../LICENSE).
