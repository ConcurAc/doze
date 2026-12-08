# To Do

## Crates
- [`doze_plugin`](crates/doze_plugin/TODO.md)
- [`doze_graph`](crates/doze_graph/TODO.md)
- [`doze_host`](crates/doze_host/TODO.md)
- [`doze_common`](crates/doze_common/README.md)

### DSP (`doze_graph`)

- [x] processing graph base (`doze_graph`)
- [x] compile time static pipelines
- [x] dynamic pipelines
- [ ] time domain processing
- [ ] frequency domain processing
- [x] sample accurate processing
- [x] sample accurate event updating

## Backends
- [`doze_clap`](backends/doze_clap/TODO.md)
- [`doze_vst3`](backends/doze_vst3/TODO.md)

---

## Design Constraints

- Real-time audio paths must be allocation-free and lock-free
- Zero unsafe code outside C interop
- One crate per clear responsibility
- Correctness before optimisation
