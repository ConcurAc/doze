//! MIDI 1.0 status-byte constants, inlined from `midi-consts` so `doze_common`
//! stays `no_std` (that crate never declared `#![no_std]` and links `std`).
//!
//! ponytail: only the channel-event status bytes the backends use are inlined.
//! Inline the `control_change` controller numbers when something needs them.

/// Channel voice messages: one status byte (type in the high nibble, channel
/// in the low nibble) followed by one or two data bytes.
pub mod channel_event {
    /// Mask the high nibble to extract the event type from a status byte.
    pub const EVENT_TYPE_MASK: u8 = 0b1111_0000;

    /// Mask the low nibble to extract the MIDI channel from a status byte.
    pub const MIDI_CHANNEL_MASK: u8 = 0b0000_1111;

    /// Note off: `[0x80 | channel, key, velocity]`.
    pub const NOTE_OFF: u8 = 0x80;

    /// Note on: `[0x90 | channel, key, velocity]`. Velocity `0` is often used
    /// as a shorthand for note off.
    pub const NOTE_ON: u8 = 0x90;

    /// Polyphonic key pressure (aftertouch): `[0xA0 | channel, key, amount]`.
    pub const POLYPHONIC_KEY_PRESSURE: u8 = 0xA0;

    /// Control change: `[0xB0 | channel, controller, value]`.
    pub const CONTROL_CHANGE: u8 = 0xB0;

    /// Program change: `[0xC0 | channel, program]`.
    pub const PROGRAM_CHANGE: u8 = 0xC0;

    /// Channel pressure (channel aftertouch): `[0xD0 | channel, amount]`.
    pub const CHANNEL_KEY_PRESSURE: u8 = 0xD0;

    /// Pitch bend change: `[0xE0 | channel, lsb, msb]`.
    pub const PITCH_BEND_CHANGE: u8 = 0xE0;
}
