use clap_sys::events::{clap_event_header, clap_input_events};

use doze_plugin::{
    events::{Event, HostEvent},
    plugin::EntityRegistry,
};

use crate::{ClapId, events::ClapEventBorrow};

struct RawClapEventIter {
    ptr: *const clap_input_events,
    get_event: unsafe extern "C" fn(*const clap_input_events, u32) -> *const clap_event_header,
    index: u32,
    size: u32,
}

impl RawClapEventIter {
    /// Wraps a CLAP input-event list, reading its size.
    ///
    /// # Safety
    /// `events` must be a valid CLAP input-event list whose `size`/`get`
    /// callbacks obey the CLAP event-list contract.
    unsafe fn new(events: &clap_input_events) -> Option<Self> {
        let get_size = events.size?;
        let get_event = events.get?;
        let ptr = events as *const _;
        // SAFETY: `get_size` is the host-provided size callback (non-null via
        // `?`), called with the valid list pointer per the caller contract.
        let size = unsafe { (get_size)(ptr) };
        Some(Self {
            ptr,
            get_event,
            index: 0,
            size,
        })
    }

    /// Fetches the next event header, skipping nulls.
    ///
    /// # Safety
    /// The wrapped list must remain valid; returned headers are only valid
    /// while the host guarantees them (typically during the current `process`).
    unsafe fn next_header(&mut self) -> Option<&clap_event_header> {
        loop {
            if self.index >= self.size {
                return None;
            }
            let i = self.index;
            self.index += 1;
            // SAFETY: `get_event` is the host callback (non-null via `new`),
            // called with the valid list pointer and an in-range index.
            if let Some(header) = unsafe { (self.get_event)(self.ptr, i).as_ref() } {
                return Some(header);
            }
        }
    }
}

/// Iterator over a CLAP input-event list, yielding doze host events.
pub struct ClapHostEventIter<'r> {
    raw: RawClapEventIter,
    entities: &'r EntityRegistry<ClapId>,
}

impl<'r> ClapHostEventIter<'r> {
    /// Creates an iterator over `input_events`, resolving ids via `entities`.
    ///
    /// # Safety
    /// `input_events` must be a valid CLAP input-event list (see
    /// [`RawClapEventIter::new`]) that outlives the iterator.
    pub unsafe fn new(
        input_events: &clap_input_events,
        entities: &'r EntityRegistry<ClapId>,
    ) -> Option<Self> {
        Some(Self {
            // SAFETY: the caller guarantees `input_events` validity.
            raw: unsafe { RawClapEventIter::new(input_events)? },
            entities,
        })
    }
}

impl<'r> Iterator for ClapHostEventIter<'r> {
    type Item = Event<HostEvent>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            // SAFETY: the wrapped list is valid for the iterator (see
            // `ClapHostEventIter::new`); `next_header` yields a valid header.
            let header = unsafe { self.raw.next_header()? };
            // SAFETY: `header` is a valid core CLAP event per the host contract.
            let event = unsafe { ClapEventBorrow::from_header(header) }
                .and_then(|e| e.into_host_event(self.entities));
            if let Some(event) = event {
                return Some(event);
            }
        }
    }
}
