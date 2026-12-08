use doze_common::identifier::WeakIdentifier;

/// A timestamped host→plugin or plugin→host event with flags.
#[derive(Debug, Clone)]
pub struct Event<E> {
    /// Sample offset within the current block (host→plugin), or `u32::MAX` to
    /// fire immediately (plugin→host).
    pub sample_offset: u32,
    /// Event attributes (e.g. live, don't-record).
    pub flags: EventFlags,
    /// The event payload.
    pub event: E,
}

/// Events the host sends to the plugin.
#[derive(Debug, Clone)]
pub enum HostEvent {
    /// Parameter change.
    Param(HostParamEvent),
    /// MIDI message.
    Midi(HostMidiEvent),
    /// Transport/time-position update.
    Transport(TransportEvent),
}

/// Events the plugin sends to the host.
#[derive(Debug, Clone)]
pub enum PluginEvent<'i> {
    /// Parameter change or gesture.
    Param(PluginParamEvent<'i>),
    /// MIDI output message.
    Midi(PluginMidiEvent),
}

/// A host-driven parameter change.
#[derive(Debug, Clone)]
pub enum HostParamEvent {
    /// Set the parameter to an absolute value.
    Value {
        /// Parameter index.
        index: usize,
        /// New plain (non-normalized) value.
        value: f64,
        /// Note/voice context, if this change is polyphonic.
        context: NoteContext,
    },
    /// Add a modulation offset to the current value.
    Modulate {
        /// Parameter index.
        index: usize,
        /// Modulation amount added to the base value.
        amount: f64,
        /// Note/voice context, if this modulation is polyphonic.
        context: NoteContext,
    },
}

/// A plugin-driven parameter change or gesture boundary.
#[derive(Debug, Clone)]
pub enum PluginParamEvent<'i> {
    /// Set the parameter to an absolute value.
    Value {
        /// Symbolic parameter identifier.
        id: WeakIdentifier<'i>,
        /// New plain (non-normalized) value.
        value: f64,
        /// Note/voice context, if this change is polyphonic.
        context: NoteContext,
    },
    /// Begin an automation gesture.
    GestureBegin {
        /// Symbolic parameter identifier.
        id: WeakIdentifier<'i>,
    },
    /// End an automation gesture.
    GestureEnd {
        /// Symbolic parameter identifier.
        id: WeakIdentifier<'i>,
    },
}

/// Optional note/voice identity attached to a parameter event for polyphonic
/// modulation.
#[derive(Debug, Clone, Copy)]
pub struct NoteContext {
    /// Host-assigned note id, if any.
    pub note_id: Option<u32>,
    /// MIDI port, if any.
    pub port: Option<u16>,
    /// MIDI channel, if any.
    pub channel: Option<u8>,
    /// MIDI key, if any.
    pub key: Option<u8>,
}

/// A MIDI message from the host.
#[derive(Debug, Clone)]
pub enum HostMidiEvent {
    /// Note-on with velocity.
    NoteOn {
        /// The note.
        note: MidiNote,
        /// Normalized velocity.
        velocity: f64,
    },
    /// Note-off with release velocity.
    NoteOff {
        /// The note.
        note: MidiNote,
        /// Normalized release velocity.
        velocity: f64,
    },
    /// Note choked (abrupt release).
    NoteChoke {
        /// The note.
        note: MidiNote,
    },
    /// Per-note expression (e.g. poly pressure, MPE).
    NoteExpression {
        /// The note.
        note: MidiNote,
        /// Which expression.
        expression: NoteExpression,
        /// Expression value.
        value: f64,
    },
    /// Control change.
    ControlChange {
        /// Source port/channel.
        port: MidiPort,
        /// Controller number.
        control_change: u8,
        /// Controller value.
        value: u8,
    },
    /// Pitch bend.
    PitchBend {
        /// Source port/channel.
        port: MidiPort,
        /// Bend value (−1.0…1.0).
        value: f32,
    },
    /// Polyphonic aftertouch.
    Pressure {
        /// The note.
        note: MidiNote,
        /// Pressure value.
        value: f32,
    },
    /// Channel pressure.
    ChannelPressure {
        /// Source port/channel.
        port: MidiPort,
        /// Pressure value.
        value: f32,
    },
    /// Program change.
    ProgramChange {
        /// Source port/channel.
        port: MidiPort,
        /// Program number.
        program: u8,
    },
    /// MIDI clock tick.
    Clock {
        /// Source port.
        port: u8,
    },
}

/// A MIDI message the plugin sends to the host.
#[derive(Debug, Clone)]
pub enum PluginMidiEvent {
    /// Note-on with velocity.
    NoteOn {
        /// The note.
        note: MidiNote,
        /// Normalized velocity.
        velocity: f64,
    },
    /// Note-off with release velocity.
    NoteOff {
        /// The note.
        note: MidiNote,
        /// Normalized release velocity.
        velocity: f64,
    },
    /// Note ended (synthesizer finished releasing).
    NoteEnd {
        /// The note.
        note: MidiNote,
    },
    /// Per-note expression (e.g. poly pressure, MPE).
    NoteExpression {
        /// The note.
        note: MidiNote,
        /// Which expression.
        expression: NoteExpression,
        /// Expression value.
        value: f64,
    },
    /// Control change.
    ControlChange {
        /// Source port/channel.
        port: MidiPort,
        /// Controller number.
        control_change: u8,
        /// Controller value.
        value: u8,
    },
    /// Pitch bend.
    PitchBend {
        /// Source port/channel.
        port: MidiPort,
        /// Bend value (−1.0…1.0).
        value: f32,
    },
    /// Polyphonic aftertouch.
    Pressure {
        /// The note.
        note: MidiNote,
        /// Pressure value.
        value: f32,
    },
    /// Channel pressure.
    ChannelPressure {
        /// Source port/channel.
        port: MidiPort,
        /// Pressure value.
        value: f32,
    },
    /// Program change.
    ProgramChange {
        /// Source port/channel.
        port: MidiPort,
        /// Program number.
        program: u8,
    },
    /// MIDI clock tick.
    Clock {
        /// Source port.
        port: u8,
    },
}

/// A MIDI port/channel address.
#[derive(Debug, Clone, Copy)]
pub struct MidiPort {
    /// Port index.
    pub port: u8,
    /// Channel index.
    pub channel: u8,
}

/// A note identity: port, channel, key, and optional host-assigned note id.
#[derive(Debug, Clone)]
pub struct MidiNote {
    /// Port index.
    pub port: u8,
    /// Channel index.
    pub channel: u8,
    /// MIDI key (note number).
    pub key: u8,
    /// Host-assigned note id, if any.
    pub note_id: Option<u32>,
}

/// The kind of per-note expression in a [`PluginMidiEvent::NoteExpression`] or
/// [`HostMidiEvent::NoteExpression`].
#[derive(Debug, Clone, Copy)]
pub enum NoteExpression {
    /// Volume (0.0–1.0).
    Volume,
    /// Pan (−1.0…1.0).
    Pan,
    /// Fine tuning.
    Tuning,
    /// Vibrato.
    Vibrato,
    /// Expression pedal.
    Expression,
    /// Filter brightness.
    Brightness,
    /// Pressure.
    Pressure,
    /// Unrecognized expression id.
    Unknown(u32),
}

/// A transport/time-position update.
#[derive(Debug, Clone)]
pub struct TransportEvent {
    /// Sample offset within the current block.
    pub sample_offset: u32,
    /// Transport state flags.
    pub flags: TransportFlags,
    /// Tempo, if applicable.
    pub bpm: Option<Tempo>,
    /// Beat-based position, if applicable.
    pub beats: Option<BeatsTimeline>,
    /// Seconds-based position, if applicable.
    pub seconds: Option<SecondsTimeline>,
    /// Time signature, if applicable.
    pub time_signature: Option<TimeSignature>,
}

/// Tempo in beats per minute with a per-beat increment.
#[derive(Debug, Clone)]
pub struct Tempo {
    /// Current tempo in BPM.
    pub bpm: f64,
    /// Change in BPM per beat.
    pub bpm_increment: f64,
}

/// Beat-based musical timeline position.
#[derive(Debug, Clone)]
pub struct BeatsTimeline {
    /// Song position in beats.
    pub song_position: f64,
    /// Beat position where the current bar starts.
    pub bar_start: f64,
    /// Current bar number.
    pub bar_number: i32,
    /// Loop start in beats.
    pub loop_start: f64,
    /// Loop end in beats.
    pub loop_end: f64,
}

/// Seconds-based timeline position.
#[derive(Debug, Clone)]
pub struct SecondsTimeline {
    /// Song position in seconds.
    pub song_pos: f64,
    /// Loop start in seconds.
    pub loop_start: f64,
    /// Loop end in seconds.
    pub loop_end: f64,
}

/// Musical time signature.
#[derive(Debug, Clone)]
pub struct TimeSignature {
    /// Beats per bar.
    pub numerator: u16,
    /// Note value of one beat.
    pub denominator: u16,
}

bitflags::bitflags! {
    /// Transport state flags.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct TransportFlags: u32 {
        /// Transport is playing.
        const PLAYING         = 1 << 0;
        /// Transport is recording.
        const RECORDING       = 1 << 1;
        /// A loop region is active.
        const LOOP_ACTIVE     = 1 << 2;
        /// Position is within pre-roll.
        const WITHIN_PRE_ROLL = 1 << 3;
    }
}

bitflags::bitflags! {
    /// Event attribute flags.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct EventFlags: u32 {
        /// Event originated from a live source (not recorded automation).
        const IS_LIVE       = 1 << 0;
        /// Do not record this event.
        const DONT_RECORD   = 1 << 1;
    }
}

/// Sink for events the plugin sends to the host.
pub trait EventSender {
    /// The event type this sender accepts.
    type Event;
    /// Returns `true` if the host accepted the event.
    fn send(&mut self, event: Self::Event) -> bool;
}
