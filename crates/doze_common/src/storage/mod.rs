mod arena;
/// A slot-based generational arena storage.
pub use arena::{Arena, ArenaHandle};

mod history;
/// A ring-like history storage overwriting the oldest entry when full.
pub use history::History;

/// Indexed element storage with a capacity and length.
pub trait Storage<T> {
    /// The handle type used to address elements.
    type Handle;

    /// Maximum number of elements this storage can hold.
    fn capacity(&self) -> usize;
    /// Number of elements currently stored.
    fn len(&self) -> usize;
    /// Immutable access by handle.
    fn get(&self, handle: Self::Handle) -> Option<&T>;
    /// Mutable access by handle.
    fn get_mut(&mut self, handle: Self::Handle) -> Option<&mut T>;
    /// Whether no elements are stored.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Whether the storage is at capacity.
    fn is_full(&self) -> bool {
        self.len() == self.capacity()
    }
}

/// Ordered storage supporting push/pop at one end.
pub trait LinearStorage<T>: Storage<T> {
    /// Appends `item`, returning it back if the storage is full.
    fn push(&mut self, item: T) -> Result<(), T>;
    /// Removes and returns the last element.
    fn pop(&mut self) -> Option<T>;
}

/// Unordered storage supporting arbitrary insertion and removal by handle.
pub trait NonLinearStorage<T>: Storage<T> {
    /// Inserts `item`, returning a handle, or the item back if full.
    fn insert(&mut self, item: T) -> Result<Self::Handle, T>;
    /// Removes the element at `handle`.
    fn remove(&mut self, handle: Self::Handle) -> Option<T>;
}

// Direct impls on the backing Vecs so the arena/history/graph stay generic
// over `S: LinearStorage<.., Handle = usize>` without a wrapper layer.
// Fully-qualified calls disambiguate the inherent methods from these traits.

impl<T, const N: usize> Storage<T> for heapless::Vec<T, N> {
    type Handle = usize;

    fn capacity(&self) -> usize {
        self.capacity()
    }
    fn len(&self) -> usize {
        self.as_slice().len()
    }
    fn get(&self, handle: usize) -> Option<&T> {
        self.as_slice().get(handle)
    }
    fn get_mut(&mut self, handle: usize) -> Option<&mut T> {
        self.as_mut_slice().get_mut(handle)
    }
}

impl<T, const N: usize> LinearStorage<T> for heapless::Vec<T, N> {
    fn push(&mut self, item: T) -> Result<(), T> {
        self.push(item)
    }
    fn pop(&mut self) -> Option<T> {
        self.pop()
    }
}

#[cfg(feature = "alloc")]
impl<T> Storage<T> for ::alloc::vec::Vec<T> {
    type Handle = usize;

    fn capacity(&self) -> usize {
        self.capacity()
    }
    fn len(&self) -> usize {
        self.as_slice().len()
    }
    fn get(&self, handle: usize) -> Option<&T> {
        self.as_slice().get(handle)
    }
    fn get_mut(&mut self, handle: usize) -> Option<&mut T> {
        self.as_mut_slice().get_mut(handle)
    }
}

#[cfg(feature = "alloc")]
impl<T> LinearStorage<T> for ::alloc::vec::Vec<T> {
    fn push(&mut self, item: T) -> Result<(), T> {
        self.push(item);
        Ok(())
    }
    fn pop(&mut self) -> Option<T> {
        self.pop()
    }
}

/// Heap-backed storage re-exports (requires feature `alloc`).
#[cfg(feature = "alloc")]
pub mod alloc {
    pub use super::{
        arena::{ArenaHandle, ArenaIterator, alloc::Arena},
        history::alloc::History,
    };
}
