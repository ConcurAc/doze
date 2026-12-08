# To Do

## VST3 Plugin Interfaces

Interfaces exposed by `doze_vst3::export!` and observed by the host. VST3 has
fewer optional interfaces than CLAP; absent ones are marked as such.

### Implemented on plugin

- [x] `audio-ports` — define audio ports
- [x] `params` — parameter management and automation
- [x] `state` — save and load plugin state via `IComponent`
- [x] `note-ports` — one event bus per note port (VST3 has no note-ports interface)
- [x] `latency` — report processing latency (`getLatencySamples`)
- [x] `gui` — generic GUI window lifecycle (`IPlugView`)
- [ ] `tail` — `getTailSamples` always returns 0
- [ ] `state-context` — no VST3 equivalent
- [ ] `render` — no plugin-side realtime/offline interface
- [ ] `audio-ports-activation` — no VST3 equivalent; bus activation is host-driven
- [ ] `audio-ports-config` — pre-defined port configurations
- [ ] `configurable-audio-ports` — request plugin apply a given port configuration
- [ ] `surround` — surround channel mapping inspection
- [ ] `ambisonic` — ambisonic channel mapping inspection
- [ ] `preset-load` — host-initiated preset loading
- [ ] `param-indication` — physical controller and automation mapping info
- [ ] `track-info` — track context provided by host
- [ ] `context-menu` — exchange context menu entries with host

### Implemented on host (`doze_vst3::host`)

- [x] `audio-ports` — set and validate the bus arrangement
- [x] `gui` — create, embed and resize the plugin window
- [ ] `params` — `IComponentHandler` only syncs editor edits; `inputParameterChanges` is not fed
- [ ] `state` — no save/restore
- [ ] `note-ports` — no note events
- [ ] `latency` — `Vst3Node::latency` reports 0
- [ ] `render` — realtime processing only
- [ ] transport — `processContext` is null

## Host Interfaces

- [x] `IComponentHandler` — receive parameter edits from the editor
- [ ] `getState`/`setState` proxies for host-side preset management

## Bundling

- [x] `export!` macro and module entry points
- [x] bundle layout documented
- [ ] automated bundle packaging
