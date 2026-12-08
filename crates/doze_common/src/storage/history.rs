use core::marker::PhantomData;

use crate::storage::{LinearStorage, Storage};

/// A fixed-capacity history that overwrites the oldest entry once full,
/// keeping entries in insertion order for oldest/recent access.
#[derive(Default)]
pub struct InnerHistory<T, S: LinearStorage<T>> {
    storage: S,
    last: usize,
    _data: PhantomData<T>,
}

impl<T, S: LinearStorage<T>> Storage<T> for InnerHistory<T, S> {
    type Handle = S::Handle;

    fn capacity(&self) -> usize {
        self.storage.capacity()
    }
    fn len(&self) -> usize {
        self.storage.len()
    }

    fn get(&self, handle: Self::Handle) -> Option<&T> {
        self.storage.get(handle)
    }

    fn get_mut(&mut self, handle: Self::Handle) -> Option<&mut T> {
        self.storage.get_mut(handle)
    }
}

impl<T, S> InnerHistory<T, S>
where
    S: LinearStorage<T, Handle = usize>,
{
    /// Number of entries currently stored.
    pub fn len(&self) -> usize {
        self.storage.len()
    }

    /// Whether no entries are stored.
    pub fn is_empty(&self) -> bool {
        self.storage.len() == 0
    }

    /// Whether the history is at capacity.
    pub fn is_full(&self) -> bool {
        self.storage.len() == self.storage.capacity()
    }

    /// Appends `item`, overwriting the oldest entry when full.
    pub fn write(&mut self, item: T) {
        let cap = self.storage.capacity();
        let Err(item) = self.storage.push(item) else {
            return;
        };

        let Some(slot) = self.storage.get_mut(self.last) else {
            unreachable!()
        };
        *slot = item;
        self.last = (self.last + 1) % cap;
    }

    /// The `steps`-th oldest entry (`0` = oldest).
    pub fn oldest(&self, steps: usize) -> Option<&T> {
        if steps >= self.len() {
            return None;
        }
        let cap = self.storage.capacity();
        let start = if self.is_full() { self.last } else { 0 };
        let i = (start + steps) % cap;
        self.storage.get(i)
    }

    /// The `steps`-th most recent entry (`0` = newest).
    pub fn recent(&self, steps: usize) -> Option<&T> {
        if steps >= self.len() {
            return None;
        }
        let cap = self.storage.capacity();
        let i = (self.last + cap - steps - 1) % cap;
        self.storage.get(i)
    }

    /// The oldest entry.
    pub fn first(&self) -> Option<&T> {
        self.oldest(0)
    }

    /// The most recent entry.
    pub fn last(&self) -> Option<&T> {
        self.recent(0)
    }

    /// Empties the history.
    pub fn clear(&mut self) {
        while self.storage.pop().is_some() {}
        self.last = 0;
    }
}

/// Fixed-size history backed by a `heapless::Vec` of `N` entries.
pub type History<T, const N: usize> = InnerHistory<T, heapless::Vec<T, N>>;

/// Heap-backed history (requires feature `alloc`).
#[cfg(feature = "alloc")]
pub mod alloc {
    use core::marker::PhantomData;

    use super::InnerHistory;

    /// Heap-allocated history.
    pub type History<T> = InnerHistory<T, ::alloc::vec::Vec<T>>;

    impl<T> History<T> {
        /// Creates an empty history with the given initial capacity.
        pub fn with_capacity(capacity: usize) -> Self {
            Self {
                storage: ::alloc::vec::Vec::with_capacity(capacity),
                last: 0,
                _data: PhantomData,
            }
        }
    }
}
