//! Core primitives shared by doze crates: audio buffers, sample formats,
//! identifiers, and IO helpers. `no_std`-capable; the `std` and `alloc`
//! features unlock collection types and allocation-backed buffers.

#![no_std]

#[cfg(feature = "alloc")]
extern crate alloc;

/// Audio buffer abstractions and plain-old-data (lock-free) buffers.
pub mod buffer;
/// Growable and history-tracked storage for hosts and editors.
pub mod storage;

/// Sample reading/writing over buffers.
pub mod io;
/// Audio sample types and numeric conversions.
pub mod sample;

/// Formatting helpers, including unit scaling/parsing (e.g. dB).
pub mod fmt;
/// Stable, hashable identifiers for plugins, ports, and parameters.
pub mod identifier;

/// Collection types (requires feature `std`).
#[cfg(feature = "std")]
pub mod collections;

/// MIDI constants re-exported for convenience.
pub use midi_consts as midi;

/// Commonly used items.
pub mod prelude {
    pub use crate::{
        io::{self, Reader, ReaderExt, Writer, WriterExt},
        sample::{Primitive, PrimitiveCast, Sample},
    };
}
