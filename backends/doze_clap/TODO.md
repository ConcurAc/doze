# To Do

## CLAP Plugin Extensions

Plugin-side interfaces declared with `doze_clap::export!` and queried by the host.

### Implemented on plugin

- [x] `audio-ports` — define audio ports
- [x] `params` — parameter management, value and modulation events
- [x] `state` — save and load plugin state
- [x] `state-context` — state with preset/duplicate/project context
- [x] `note-ports` — advertise note ports and dialects (CLAP, MIDI, MPE, MIDI 2.0)
- [x] `latency` — report processing latency to host
- [x] `tail` — report processing tail length
- [x] `render` — realtime vs offline render mode
- [x] `gui` — generic GUI window lifecycle
- [x] `audio-ports-activation` — activate and deactivate individual audio ports
- [ ] `voice-info` — voice count for polyphonic modulation
- [ ] `audio-ports-config` — pre-defined port configurations
- [ ] `configurable-audio-ports` — request plugin apply a given port configuration
- [ ] `surround` — surround channel mapping inspection
- [ ] `ambisonic` — ambisonic channel mapping inspection
- [ ] `remote-controls` — bank of 8-knob controller mappings
- [ ] `note-name` — named notes, useful for drum machines
- [ ] `preset-load` — host-initiated preset loading
- [ ] `param-indication` — physical controller and automation mapping info
- [ ] `track-info` — track context provided by host
- [ ] `context-menu` — exchange context menu entries with host

### Implemented on host (`doze_clap::host`)

- [x] `audio-ports` — query and validate the plugin's port layout
- [x] `gui` — create, embed and resize the plugin window
- [ ] `params` — currently only validated; no automation events are sent
- [ ] `state` — no save/restore
- [ ] `state-context` — no save/restore
- [ ] `note-ports` — no note routing
- [ ] `latency` — `ClapNode::latency` reports 0
- [ ] `tail` — not queried
- [ ] `render` — no offline rendering
- [ ] `audio-ports-activation` — not driven

## CLAP Host Extensions

Extensions the host provides and the plugin may query.

- [x] `log` — aggregate plugin logs via host
- [x] `thread-check` — validate current thread context
- [ ] `thread-pool` — submit work to the host thread pool
- [ ] `timer-support` — register periodic timer callbacks
- [ ] `posix-fd-support` — register I/O handlers
- [ ] `event-registry` — query supported event types from host
- [ ] `transport-control` — plugin control of host transport (draft)
