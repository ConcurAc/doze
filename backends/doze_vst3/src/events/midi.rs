//! MIDI: VST3 `IEventList` <-> host MIDI events.

use doze_common::midi::channel_event::{
    CHANNEL_KEY_PRESSURE, CONTROL_CHANGE, EVENT_TYPE_MASK, MIDI_CHANNEL_MASK, NOTE_OFF, NOTE_ON,
    PITCH_BEND_CHANGE, POLYPHONIC_KEY_PRESSURE, PROGRAM_CHANGE,
};
use doze_plugin::events::{
    Event, EventFlags, HostEvent, HostMidiEvent, MidiNote, MidiPort, NoteExpression,
    PluginMidiEvent,
};
use vst3::Steinberg::{
    kResultOk,
    Vst::{
        DataEvent, Event as Vst3Event, Event_, Event__type0, IEventList, NoteExpressionTypeIDs_,
        NoteExpressionValueEvent, NoteOffEvent, NoteOnEvent, PolyPressureEvent,
    },
};

const MIDI_CLOCK: u8 = 0xF8;
const MIDI_MAX_VALUE: f64 = 127.0;
const MIDI_MAX_VALUE_F32: f32 = 127.0;
const MIDI_PITCH_BEND_CENTER: i16 = 8192;
const MIDI_PITCH_BEND_MSB_SHIFT: u8 = 7;
const NO_NOTE_ID: i32 = -1;

/// Number of data-event payloads a block may hand to the host.
///
/// `IEventList::addEvent` copies the event struct but not the bytes it points
/// at, so the payload must stay stable until the host consumes the list. This
/// storage lives on the component and is reset at the start of each block.
const MAX_DATA_EVENTS: usize = 128;

/// Stable storage for MIDI data-event payloads within a block.
pub struct Vst3MidiData {
    bytes: std::cell::UnsafeCell<[[u8; 3]; MAX_DATA_EVENTS]>,
    len: std::cell::Cell<usize>,
}

impl Vst3MidiData {
    /// Allocate empty payload storage.
    pub fn new() -> Self {
        Self {
            bytes: std::cell::UnsafeCell::new([[0; 3]; MAX_DATA_EVENTS]),
            len: std::cell::Cell::new(0),
        }
    }

    /// Drop last block's payloads. Safe because the host has consumed the
    /// previous event list before starting the next block.
    pub fn reset(&self) {
        self.len.set(0);
    }

    /// Copies `bytes` into stable storage and returns a pointer the host may
    /// read after `process` returns.
    fn store(&self, bytes: [u8; 3]) -> Option<*const u8> {
        let index = self.len.get();
        if index >= MAX_DATA_EVENTS {
            return None;
        }
        self.len.set(index + 1);
        // SAFETY: `index < MAX_DATA_EVENTS`, and this block is the only writer.
        let slot = unsafe { (&mut *self.bytes.get()).get_unchecked_mut(index) };
        *slot = bytes;
        Some(slot.as_ptr())
    }
}

impl Default for Vst3MidiData {
    fn default() -> Self {
        Self::new()
    }
}

fn note(channel: i16, pitch: i16, note_id: i32, port: u8) -> MidiNote {
    MidiNote {
        port,
        channel: channel.max(0) as u8,
        key: pitch.max(0) as u8,
        note_id: (note_id != NO_NOTE_ID).then_some(note_id as u32),
    }
}

/// Iterator over incoming VST3 events.
pub struct Vst3Events {
    list: *mut IEventList,
    count: i32,
    index: i32,
}

impl Vst3Events {
    /// Wrap an event list (or null for none) and read its count once.
    pub fn new(list: *mut IEventList) -> Self {
        let count = if list.is_null() {
            0
        } else {
            // SAFETY: the vtbl callbacks are valid for the non-null COM pointer.
            unsafe { ((*(*list).vtbl).getEventCount)(list) }
        };
        Self {
            list,
            count,
            index: 0,
        }
    }
}

impl Iterator for Vst3Events {
    type Item = Event<HostEvent>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.index < self.count {
            let index = self.index;
            self.index += 1;
            // SAFETY: the struct is plain-old-data; zeroed is a valid initial value.
            let mut event: Vst3Event = unsafe { std::mem::zeroed() };
            let result = unsafe { ((*(*self.list).vtbl).getEvent)(self.list, index, &mut event) };
            if result == kResultOk {
                if let Some(event) = to_host_event(&event) {
                    return Some(event);
                }
            }
        }
        None
    }
}

fn to_host_event(event: &Vst3Event) -> Option<Event<HostEvent>> {
    let sample_offset = event.sampleOffset.max(0) as u32;
    let port = event.busIndex.max(0) as u8;
    let midi = match event.r#type as u32 {
        Event_::EventTypes_::kNoteOnEvent => {
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            let note_on = unsafe { event.__field0.noteOn };
            HostMidiEvent::NoteOn {
                note: note(note_on.channel, note_on.pitch, note_on.noteId, port),
                velocity: note_on.velocity as f64,
            }
        }
        Event_::EventTypes_::kNoteOffEvent => {
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            let note_off = unsafe { event.__field0.noteOff };
            HostMidiEvent::NoteOff {
                note: note(note_off.channel, note_off.pitch, note_off.noteId, port),
                velocity: note_off.velocity as f64,
            }
        }
        Event_::EventTypes_::kPolyPressureEvent => {
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            let pressure = unsafe { event.__field0.polyPressure };
            HostMidiEvent::Pressure {
                note: note(pressure.channel, pressure.pitch, pressure.noteId, port),
                value: pressure.pressure,
            }
        }
        Event_::EventTypes_::kDataEvent => {
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            let data = unsafe { event.__field0.data };
            let size = data.size.min(3) as usize;
            if data.bytes.is_null() || size == 0 {
                return None;
            }
            let bytes = unsafe { std::slice::from_raw_parts(data.bytes, size) };
            midi_bytes_to_host(bytes, port)?
        }
        Event_::EventTypes_::kNoteExpressionValueEvent => {
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            let value = unsafe { event.__field0.noteExpressionValue };
            HostMidiEvent::NoteExpression {
                note: note(0, 0, value.noteId, port),
                expression: expression_from_id(value.typeId),
                value: value.value,
            }
        }
        _ => return None,
    };

    Some(Event {
        sample_offset,
        flags: EventFlags::empty(),
        event: HostEvent::Midi(midi),
    })
}

fn midi_bytes_to_host(bytes: &[u8], port: u8) -> Option<HostMidiEvent> {
    let status = *bytes.first()?;
    let data1 = bytes.get(1).copied().unwrap_or(0);
    let data2 = bytes.get(2).copied().unwrap_or(0);

    if status == MIDI_CLOCK {
        return Some(HostMidiEvent::Clock { port });
    }

    let channel = status & MIDI_CHANNEL_MASK;
    let event = match status & EVENT_TYPE_MASK {
        NOTE_ON if data2 > 0 => HostMidiEvent::NoteOn {
            note: MidiNote {
                port,
                channel,
                key: data1,
                note_id: None,
            },
            velocity: data2 as f64 / MIDI_MAX_VALUE,
        },
        NOTE_OFF | NOTE_ON => HostMidiEvent::NoteOff {
            note: MidiNote {
                port,
                channel,
                key: data1,
                note_id: None,
            },
            velocity: data2 as f64 / MIDI_MAX_VALUE,
        },
        PITCH_BEND_CHANGE => HostMidiEvent::PitchBend {
            port: MidiPort { port, channel },
            value: {
                let raw = ((data2 as u16) << MIDI_PITCH_BEND_MSB_SHIFT) | data1 as u16;
                (raw as f32 - MIDI_PITCH_BEND_CENTER as f32) / MIDI_PITCH_BEND_CENTER as f32
            },
        },
        POLYPHONIC_KEY_PRESSURE => HostMidiEvent::Pressure {
            note: MidiNote {
                port,
                channel,
                key: data1,
                note_id: None,
            },
            value: data2 as f32 / MIDI_MAX_VALUE_F32,
        },
        CHANNEL_KEY_PRESSURE => HostMidiEvent::ChannelPressure {
            port: MidiPort { port, channel },
            value: data1 as f32 / MIDI_MAX_VALUE_F32,
        },
        PROGRAM_CHANGE => HostMidiEvent::ProgramChange {
            port: MidiPort { port, channel },
            program: data1,
        },
        CONTROL_CHANGE => HostMidiEvent::ControlChange {
            port: MidiPort { port, channel },
            control_change: data1,
            value: data2,
        },
        _ => return None,
    };
    Some(event)
}

/// Writes a plugin MIDI event into the host's output event list.
///
/// `data` owns the payload for 2-3 byte data events; the host reads the list
/// after `process` returns, so the pointer must not refer to this stack frame.
pub fn send_plugin_midi(
    list: *mut IEventList,
    midi: &PluginMidiEvent,
    sample_offset: u32,
    data: &Vst3MidiData,
) -> bool {
    if list.is_null() {
        return false;
    }

    let mut event = match midi {
        PluginMidiEvent::NoteOn { note, velocity } => Vst3Event {
            busIndex: note.port as i32,
            sampleOffset: sample_offset as i32,
            ppqPosition: 0.0,
            flags: 0,
            r#type: Event_::EventTypes_::kNoteOnEvent as u16,
            __field0: Event__type0 {
                noteOn: NoteOnEvent {
                    channel: note.channel as i16,
                    pitch: note.key as i16,
                    tuning: 0.0,
                    velocity: *velocity as f32,
                    length: 0,
                    noteId: note.note_id.map_or(NO_NOTE_ID, |id| id as i32),
                },
            },
        },
        PluginMidiEvent::NoteOff { note, velocity } => Vst3Event {
            busIndex: note.port as i32,
            sampleOffset: sample_offset as i32,
            ppqPosition: 0.0,
            flags: 0,
            r#type: Event_::EventTypes_::kNoteOffEvent as u16,
            __field0: Event__type0 {
                noteOff: NoteOffEvent {
                    channel: note.channel as i16,
                    pitch: note.key as i16,
                    velocity: *velocity as f32,
                    noteId: note.note_id.map_or(NO_NOTE_ID, |id| id as i32),
                    tuning: 0.0,
                },
            },
        },
        PluginMidiEvent::Pressure { note, value } => Vst3Event {
            busIndex: note.port as i32,
            sampleOffset: sample_offset as i32,
            ppqPosition: 0.0,
            flags: 0,
            r#type: Event_::EventTypes_::kPolyPressureEvent as u16,
            __field0: Event__type0 {
                polyPressure: PolyPressureEvent {
                    channel: note.channel as i16,
                    pitch: note.key as i16,
                    pressure: *value,
                    noteId: note.note_id.map_or(NO_NOTE_ID, |id| id as i32),
                },
            },
        },
        PluginMidiEvent::NoteExpression {
            note,
            expression,
            value,
        } => {
            let Some(type_id) = expression_id(*expression) else {
                return false;
            };
            Vst3Event {
                busIndex: note.port as i32,
                sampleOffset: sample_offset as i32,
                ppqPosition: 0.0,
                flags: 0,
                r#type: Event_::EventTypes_::kNoteExpressionValueEvent as u16,
                __field0: Event__type0 {
                    noteExpressionValue: NoteExpressionValueEvent {
                        typeId: type_id,
                        noteId: note.note_id.map_or(NO_NOTE_ID, |id| id as i32),
                        value: *value,
                    },
                },
            }
        }
        _ => {
            let Some((port, bytes)) = midi_bytes(midi) else {
                return false;
            };
            let Some(pointer) = data.store(bytes) else {
                return false;
            };
            Vst3Event {
                busIndex: port as i32,
                sampleOffset: sample_offset as i32,
                ppqPosition: 0.0,
                flags: 0,
                r#type: Event_::EventTypes_::kDataEvent as u16,
                __field0: Event__type0 {
                    data: DataEvent {
                        size: 3,
                        r#type: 0,
                        bytes: pointer,
                    },
                },
            }
        }
    };

    // SAFETY: the vtbl callbacks are valid for the non-null COM pointer.
    unsafe { ((*(*list).vtbl).addEvent)(list, &mut event) == kResultOk }
}

fn expression_from_id(type_id: u32) -> NoteExpression {
    match type_id {
        NoteExpressionTypeIDs_::kVolumeTypeID => NoteExpression::Volume,
        NoteExpressionTypeIDs_::kPanTypeID => NoteExpression::Pan,
        NoteExpressionTypeIDs_::kTuningTypeID => NoteExpression::Tuning,
        NoteExpressionTypeIDs_::kVibratoTypeID => NoteExpression::Vibrato,
        NoteExpressionTypeIDs_::kExpressionTypeID => NoteExpression::Expression,
        NoteExpressionTypeIDs_::kBrightnessTypeID => NoteExpression::Brightness,
        other => NoteExpression::Unknown(other),
    }
}

fn expression_id(expression: NoteExpression) -> Option<u32> {
    Some(match expression {
        NoteExpression::Volume => NoteExpressionTypeIDs_::kVolumeTypeID,
        NoteExpression::Pan => NoteExpressionTypeIDs_::kPanTypeID,
        NoteExpression::Tuning => NoteExpressionTypeIDs_::kTuningTypeID,
        NoteExpression::Vibrato => NoteExpressionTypeIDs_::kVibratoTypeID,
        NoteExpression::Expression => NoteExpressionTypeIDs_::kExpressionTypeID,
        NoteExpression::Brightness => NoteExpressionTypeIDs_::kBrightnessTypeID,
        NoteExpression::Unknown(id) => id,
        // VST3 has no note-expression pressure; poly pressure carries it.
        NoteExpression::Pressure => return None,
    })
}

fn midi_bytes(midi: &PluginMidiEvent) -> Option<(u8, [u8; 3])> {
    let (port, bytes) = match midi {
        PluginMidiEvent::ControlChange {
            port,
            control_change,
            value,
        } => (
            port.port,
            [CONTROL_CHANGE | port.channel, *control_change, *value],
        ),
        PluginMidiEvent::PitchBend { port, value } => {
            let raw =
                (*value * MIDI_PITCH_BEND_CENTER as f32 + MIDI_PITCH_BEND_CENTER as f32) as u16;
            let lsb = (raw & 0x7F) as u8;
            let msb = ((raw >> MIDI_PITCH_BEND_MSB_SHIFT) & 0x7F) as u8;
            (port.port, [PITCH_BEND_CHANGE | port.channel, lsb, msb])
        }
        PluginMidiEvent::ChannelPressure { port, value } => (
            port.port,
            [
                CHANNEL_KEY_PRESSURE | port.channel,
                (*value * MIDI_MAX_VALUE_F32) as u8,
                0,
            ],
        ),
        PluginMidiEvent::ProgramChange { port, program } => {
            (port.port, [PROGRAM_CHANGE | port.channel, *program, 0])
        }
        PluginMidiEvent::Clock { port } => (*port, [MIDI_CLOCK, 0, 0]),
        _ => return None,
    };
    Some((port, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_payloads_stay_valid_after_more_stores() {
        let data = Vst3MidiData::new();
        let first = data.store([1, 2, 3]).expect("first");
        let second = data.store([4, 5, 6]).expect("second");
        assert_ne!(first, second);
        // SAFETY: `store` wrote three bytes at each pointer this block.
        unsafe {
            assert_eq!(std::slice::from_raw_parts(first, 3), &[1, 2, 3]);
            assert_eq!(std::slice::from_raw_parts(second, 3), &[4, 5, 6]);
        }
    }

    #[test]
    fn note_on_maps_to_host_note() {
        let event = Vst3Event {
            busIndex: 0,
            sampleOffset: 12,
            ppqPosition: 0.0,
            flags: 0,
            r#type: Event_::EventTypes_::kNoteOnEvent as u16,
            __field0: Event__type0 {
                noteOn: NoteOnEvent {
                    channel: 1,
                    pitch: 60,
                    tuning: 0.0,
                    velocity: 0.75,
                    length: 0,
                    noteId: 7,
                },
            },
        };

        let mapped = to_host_event(&event).expect("note on");
        assert_eq!(mapped.sample_offset, 12);
        match mapped.event {
            HostEvent::Midi(HostMidiEvent::NoteOn { note, velocity }) => {
                assert_eq!(note.key, 60);
                assert_eq!(note.channel, 1);
                assert_eq!(note.note_id, Some(7));
                assert!((velocity - 0.75).abs() < 1e-6);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}
