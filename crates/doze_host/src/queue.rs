//! Lock-free single-producer/single-consumer queue for parameter events.
//!
//! The host's control thread is the producer ([`HostParams::set`]); the audio
//! thread is the consumer (drained at the start of each process block). One
//! slot per pending change, no allocation and no lock on either side.
//!
//! [`HostParams::set`]: crate::HostParams::set
#![allow(unsafe_code)]

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A parameter value change queued for the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamEvent {
    /// Stable parameter id, as the plugin format defines it.
    pub id: u32,
    /// Value, already in the format the process callback consumes (CLAP plain,
    /// VST3 normalized).
    pub value: f64,
}

/// Bounded lock-free SPSC ring of [`ParamEvent`]s.
pub struct ParamEventQueue {
    head: AtomicUsize,
    tail: AtomicUsize,
    mask: usize,
    slots: Box<[UnsafeCell<MaybeUninit<ParamEvent>>]>,
}

// SAFETY: `slots` is only ever accessed by one producer (`push`) and one
// consumer (`pop`); the atomics order the two sides. `ParamEvent` is `Copy`.
unsafe impl Send for ParamEventQueue {}
unsafe impl Sync for ParamEventQueue {}

impl ParamEventQueue {
    /// A ring holding at least `capacity` events (rounded up to a power of two).
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.next_power_of_two().max(2);
        let slots = (0..cap)
            .map(|_| UnsafeCell::new(MaybeUninit::uninit()))
            .collect();
        Self {
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            mask: cap - 1,
            slots,
        }
    }

    /// Enqueue an event. Returns `false` (and drops the event) when full.
    pub fn push(&self, event: ParamEvent) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= self.slots.len() {
            return false;
        }
        // SAFETY: `head & mask` is a slot the producer owns while the ring is
        // not full; the consumer cannot have caught up to `head` yet.
        unsafe { (*self.slots.get_unchecked(head & self.mask).get()).write(event) };
        self.head.store(head.wrapping_add(1), Ordering::Release);
        true
    }

    /// Dequeue an event, or `None` when empty.
    pub fn pop(&self) -> Option<ParamEvent> {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Relaxed);
        if head == tail {
            return None;
        }
        // SAFETY: `tail & mask` holds an event the producer has fully written
        // (the `Acquire` load of `head` synchronizes with its `Release` store).
        let event =
            unsafe { (*self.slots.get_unchecked(tail & self.mask).get()).assume_init_read() };
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        Some(event)
    }
}

impl Default for ParamEventQueue {
    fn default() -> Self {
        Self::new(64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_preserves_order() {
        let queue = ParamEventQueue::new(4);
        for i in 0..4 {
            assert!(queue.push(ParamEvent {
                id: i,
                value: i as f64
            }));
        }
        assert!(!queue.push(ParamEvent { id: 9, value: 9.0 }));
        for i in 0..4 {
            assert_eq!(
                queue.pop(),
                Some(ParamEvent {
                    id: i,
                    value: i as f64
                })
            );
        }
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn wraps_when_producer_and_consumer_advance() {
        let queue = ParamEventQueue::new(4);
        for i in 0..8 {
            assert!(queue.push(ParamEvent {
                id: i,
                value: i as f64
            }));
            assert_eq!(queue.pop().map(|e| e.id), Some(i));
        }
        assert_eq!(queue.pop(), None);
    }
}
