//! Conversion between CLAP's C event structs and doze's format-neutral events.

/// Iterators over CLAP event lists.
pub mod iter;
/// MIDI/note event conversion.
pub mod midi;
/// Parameter event conversion.
pub mod param;
/// Transport event conversion.
pub mod transport;

use clap_sys::events::{
    CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_DONT_RECORD, CLAP_EVENT_IS_LIVE, CLAP_EVENT_MIDI,
    CLAP_EVENT_NOTE_CHOKE, CLAP_EVENT_NOTE_END, CLAP_EVENT_NOTE_EXPRESSION, CLAP_EVENT_NOTE_OFF,
    CLAP_EVENT_NOTE_ON, CLAP_EVENT_PARAM_GESTURE_BEGIN, CLAP_EVENT_PARAM_GESTURE_END,
    CLAP_EVENT_PARAM_MOD, CLAP_EVENT_PARAM_VALUE, CLAP_EVENT_TRANSPORT, clap_event_header,
    clap_event_midi, clap_event_note, clap_event_note_expression, clap_event_param_gesture,
    clap_event_param_mod, clap_event_param_value, clap_event_transport, clap_output_events,
};

use doze_plugin::{
    events::{Event, EventFlags, EventSender, HostEvent, PluginEvent},
    plugin::EntityRegistry,
};

use std::marker::PhantomData;

use crate::ClapId;

const CLAP_NOTE_WILDCARD: i32 = -1;

fn make_header<T>(type_: u16, time: u32, flags: ClapEventFlags) -> clap_event_header {
    clap_event_header {
        size: size_of::<T>() as u32,
        time,
        space_id: CLAP_CORE_EVENT_SPACE_ID,
        type_,
        flags: flags.bits(),
    }
}

/// An owned CLAP event: one of the core CLAP event structs, tagged by variant.
pub enum ClapEvent {
    /// Parameter value change.
    ParamValue(clap_event_param_value),
    /// Parameter modulation.
    ParamMod(clap_event_param_mod),
    /// Parameter gesture begin/end.
    ParamGesture(clap_event_param_gesture),
    /// Note on/off/choke/end.
    Note(clap_event_note),
    /// Per-note expression.
    NoteExpression(clap_event_note_expression),
    /// MIDI message.
    Midi(clap_event_midi),
    /// Transport update.
    Transport(clap_event_transport),
}

/// A borrowed view of a CLAP event read from a raw header.
pub enum ClapEventBorrow<'e> {
    /// Parameter value change.
    ParamValue(&'e clap_event_param_value),
    /// Parameter modulation.
    ParamMod(&'e clap_event_param_mod),
    /// Parameter gesture begin/end.
    ParamGesture(&'e clap_event_param_gesture),
    /// Note on/off/choke/end.
    Note(&'e clap_event_note),
    /// Per-note expression.
    NoteExpression(&'e clap_event_note_expression),
    /// MIDI message.
    Midi(&'e clap_event_midi),
    /// Transport update.
    Transport(&'e clap_event_transport),
}

impl ClapEvent {
    /// The shared event header of this event.
    pub fn header(&self) -> *const clap_event_header {
        match self {
            ClapEvent::ParamValue(e) => &e.header,
            ClapEvent::ParamMod(e) => &e.header,
            ClapEvent::ParamGesture(e) => &e.header,
            ClapEvent::Note(e) => &e.header,
            ClapEvent::NoteExpression(e) => &e.header,
            ClapEvent::Midi(e) => &e.header,
            ClapEvent::Transport(e) => &e.header,
        }
    }
}

impl ClapEventBorrow<'_> {
    /// Reinterprets a raw CLAP event header as the matching typed variant.
    ///
    /// # Safety
    /// `header` must point to a valid CLAP core event whose concrete type
    /// matches its `type_` field, as guaranteed by the CLAP host contract.
    pub unsafe fn from_header(header: &clap_event_header) -> Option<Self> {
        // custom event space unsupported
        if header.space_id != CLAP_CORE_EVENT_SPACE_ID {
            return None;
        }

        let ptr = header as *const _;
        // SAFETY: `ptr` points at a valid core event (caller contract); `type_`
        // selects the matching struct and `as_ref` rejects null.
        unsafe {
            match header.type_ as u16 {
                CLAP_EVENT_PARAM_VALUE => Some(Self::ParamValue(
                    (ptr as *const clap_event_param_value).as_ref()?,
                )),
                CLAP_EVENT_PARAM_MOD => Some(Self::ParamMod(
                    (ptr as *const clap_event_param_mod).as_ref()?,
                )),
                CLAP_EVENT_PARAM_GESTURE_BEGIN | CLAP_EVENT_PARAM_GESTURE_END => Some(
                    Self::ParamGesture((ptr as *const clap_event_param_gesture).as_ref()?),
                ),
                CLAP_EVENT_NOTE_ON
                | CLAP_EVENT_NOTE_OFF
                | CLAP_EVENT_NOTE_CHOKE
                | CLAP_EVENT_NOTE_END => {
                    Some(Self::Note((ptr as *const clap_event_note).as_ref()?))
                }
                CLAP_EVENT_NOTE_EXPRESSION => Some(Self::NoteExpression(
                    (ptr as *const clap_event_note_expression).as_ref()?,
                )),
                CLAP_EVENT_MIDI => Some(Self::Midi((ptr as *const clap_event_midi).as_ref()?)),
                CLAP_EVENT_TRANSPORT => Some(Self::Transport(
                    (ptr as *const clap_event_transport).as_ref()?,
                )),
                _ => None,
            }
        }
    }
}

impl<'r> ClapEventBorrow<'_> {
    /// Converts this borrowed CLAP event into a host-facing doze event.
    pub fn into_host_event(self, registry: &'r EntityRegistry<ClapId>) -> Option<Event<HostEvent>> {
        match self {
            ClapEventBorrow::ParamValue(e) => param::clap_param_value_to_host_event(e, registry),
            ClapEventBorrow::ParamMod(e) => param::clap_param_mod_to_host_event(e, registry),
            ClapEventBorrow::ParamGesture(_) => None,
            ClapEventBorrow::Note(e) => midi::clap_note_to_host_event(e),
            ClapEventBorrow::NoteExpression(e) => midi::clap_note_expression_to_host_event(e),
            ClapEventBorrow::Midi(e) => midi::clap_midi_to_host_event(e),
            ClapEventBorrow::Transport(e) => Some(transport::clap_transport_to_host_event(e)),
        }
    }
}

/// Converts a doze plugin→host event into a CLAP event, if representable.
pub fn plugin_event_to_clap_event(event: &Event<PluginEvent<'_>>) -> Option<ClapEvent> {
    param::param_event_to_clap(event).or_else(|| midi::midi_event_to_clap(event))
}

bitflags::bitflags! {
    /// CLAP event attribute flags.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ClapEventFlags: u32 {
        /// Event originated from a live source.
        const IS_LIVE     = CLAP_EVENT_IS_LIVE;
        /// Do not record this event.
        const DONT_RECORD = CLAP_EVENT_DONT_RECORD;
    }
}

const CLAP_EVENT_FLAG_MAPPING: &[(EventFlags, ClapEventFlags)] = &[
    (EventFlags::IS_LIVE, ClapEventFlags::IS_LIVE),
    (EventFlags::DONT_RECORD, ClapEventFlags::DONT_RECORD),
];

impl From<ClapEventFlags> for EventFlags {
    fn from(value: ClapEventFlags) -> Self {
        CLAP_EVENT_FLAG_MAPPING
            .iter()
            .filter(|(_, c)| value.contains(*c))
            .fold(EventFlags::empty(), |acc, (f, _)| acc | *f)
    }
}

impl From<EventFlags> for ClapEventFlags {
    fn from(value: EventFlags) -> Self {
        CLAP_EVENT_FLAG_MAPPING
            .iter()
            .filter(|(f, _)| value.contains(*f))
            .fold(ClapEventFlags::empty(), |acc, (_, c)| acc | *c)
    }
}

/// Sends plugin→host events through CLAP's `clap_output_events.try_push`.
pub struct ClapEventSender<'h, 'p> {
    /// The CLAP output-event list supplied by the host.
    clap_output_events: &'h clap_output_events,
    /// The host's push callback; non-null per [`ClapEventSender::new`].
    tx: &'h unsafe extern "C" fn(*const clap_output_events, *const clap_event_header) -> bool,
    _plugin: PhantomData<&'p ()>,
}

impl<'h, 'p> EventSender for ClapEventSender<'h, 'p> {
    type Event = Event<PluginEvent<'p>>;

    fn send(&mut self, event: Self::Event) -> bool {
        let Some(event) = plugin_event_to_clap_event(&event) else {
            return false;
        };
        // SAFETY: `tx` is the host-provided push callback (non-null by
        // construction); the event and its header stay alive for the duration
        // of the call, as CLAP requires.
        unsafe { (self.tx)(self.clap_output_events, event.header()) }
    }
}

impl<'h, 'p> ClapEventSender<'h, 'p> {
    /// Wraps a host output-event list, or `None` if it has no push callback.
    pub fn new(output_events: &'h clap_output_events) -> Option<Self> {
        Some(Self {
            clap_output_events: output_events,
            tx: output_events.try_push.as_ref()?,
            _plugin: PhantomData,
        })
    }
}
