use core::marker::PhantomData;

use crate::storage::{LinearStorage, NonLinearStorage, Storage};

/// A slot in an arena: either occupied by an item or part of the free list.
pub enum Slot<T> {
    Occupied {
        item: T,
        generation: u32,
        next: Option<usize>,
        prev: Option<usize>,
    },
    Free {
        next: Option<usize>,
        generation: u32,
    },
}

impl<T> Slot<T> {
    fn generation(&self) -> u32 {
        match self {
            Slot::Occupied { generation, .. } => *generation,
            Slot::Free { generation, .. } => *generation,
        }
    }
}

/// A generation-checked handle into an arena. Reused slots bump the generation
/// so stale handles fail lookups instead of returning unrelated items.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct ArenaHandle {
    slot: usize,
    generation: u32,
}

/// A generational arena over a linear slot store.
pub struct InnerArena<T, S>
where
    S: LinearStorage<Slot<T>>, {
    slots: S,
    occupied: Option<usize>,
    free: Option<usize>,
    count: usize,
    _data: PhantomData<T>,
}

impl<T, S> Default for InnerArena<T, S>
where
    S: LinearStorage<Slot<T>> + Default,
{
    fn default() -> Self {
        Self {
            slots: S::default(),
            occupied: None,
            free: None,
            count: 0,
            _data: PhantomData,
        }
    }
}

impl<T, S> InnerArena<T, S>
where
    S: LinearStorage<Slot<T>, Handle = usize>,
{
    fn link_at_head(&mut self, index: usize) {
        // Point new slot at current head
        if let Some(Slot::Occupied { next, .. }) = self.slots.get_mut(index) {
            *next = self.occupied;
        }
        // Back-link old head to new slot
        if let Some(head) = self.occupied {
            if let Some(Slot::Occupied { prev, .. }) = self.slots.get_mut(head) {
                *prev = Some(index);
            }
        }
        self.occupied = Some(index);
    }

    fn unlink(&mut self, index: usize) {
        let (next, prev) = match self.slots.get(index) {
            Some(Slot::Occupied { next, prev, .. }) => (*next, *prev),
            _ => return,
        };
        match prev {
            Some(p) => {
                if let Some(Slot::Occupied { next: p_next, .. }) = self.slots.get_mut(p) {
                    *p_next = next;
                }
            }
            None => self.occupied = next,
        }
        if let Some(n) = next {
            if let Some(Slot::Occupied { prev: n_prev, .. }) = self.slots.get_mut(n) {
                *n_prev = prev;
            }
        }
    }

    /// Iterates occupied entries in insertion order (most recent first).
    pub fn iter(&self) -> ArenaIterator<'_, T, S> {
        ArenaIterator {
            arena: self,
            next: self.occupied,
        }
    }
}

impl<T, S> Storage<T> for InnerArena<T, S>
where
    S: LinearStorage<Slot<T>, Handle = usize>,
{
    type Handle = ArenaHandle;

    fn capacity(&self) -> usize {
        self.slots.capacity()
    }

    fn len(&self) -> usize {
        self.count
    }

    fn get(&self, handle: Self::Handle) -> Option<&T> {
        match self.slots.get(handle.slot)? {
            Slot::Occupied {
                item, generation, ..
            } if *generation == handle.generation => Some(item),
            _ => None,
        }
    }

    fn get_mut(&mut self, handle: Self::Handle) -> Option<&mut T> {
        match self.slots.get_mut(handle.slot)? {
            Slot::Occupied {
                item, generation, ..
            } if *generation == handle.generation => Some(item),
            _ => None,
        }
    }
}

impl<T, S> NonLinearStorage<T> for InnerArena<T, S>
where
    S: LinearStorage<Slot<T>, Handle = usize>,
{
    fn insert(&mut self, item: T) -> Result<Self::Handle, T> {
        // Try to reuse a free slot
        if let Some(free_index) = self.free {
            if let Some(slot @ Slot::Free { .. }) = self.slots.get_mut(free_index) {
                let generation = slot.generation();
                self.free = match slot {
                    Slot::Free { next, .. } => *next,
                    _ => None,
                };

                *slot = Slot::Occupied {
                    item,
                    generation,
                    next: None,
                    prev: None,
                };

                self.link_at_head(free_index);
                self.count += 1;

                return Ok(ArenaHandle {
                    slot: free_index,
                    generation,
                });
            }
        }

        // Allocate a new slot
        let index = self.slots.len();
        self.slots
            .push(Slot::Occupied {
                item,
                generation: 0,
                next: None,
                prev: None,
            })
            .map_err(|slot| match slot {
                Slot::Occupied { item, .. } => item,
                Slot::Free { .. } => unreachable!(),
            })?;

        self.link_at_head(index);
        self.count += 1;

        Ok(ArenaHandle {
            slot: index,
            generation: 0,
        })
    }

    fn remove(&mut self, handle: Self::Handle) -> Option<T> {
        let generation = match self.slots.get(handle.slot)? {
            Slot::Occupied { generation, .. } if *generation == handle.generation => *generation,
            _ => return None,
        };

        self.unlink(handle.slot);

        let old = core::mem::replace(
            self.slots.get_mut(handle.slot)?,
            Slot::Free {
                next: self.free,
                generation: generation.saturating_add(1),
            },
        );

        self.free = Some(handle.slot);
        self.count -= 1;

        match old {
            Slot::Occupied { item, .. } => Some(item),
            Slot::Free { .. } => unreachable!(),
        }
    }
}

/// Iterator over an arena's occupied entries, yielding `(handle, &item)`.
pub struct ArenaIterator<'a, T, S>
where
    S: LinearStorage<Slot<T>>, {
    arena: &'a InnerArena<T, S>,
    next: Option<usize>,
}

impl<'a, T, S> Iterator for ArenaIterator<'a, T, S>
where
    S: LinearStorage<Slot<T>, Handle = usize>,
{
    type Item = (ArenaHandle, &'a T);

    fn next(&mut self) -> Option<Self::Item> {
        let index = self.next?;
        match self.arena.slots.get(index)? {
            Slot::Occupied {
                item,
                generation,
                next,
                ..
            } => {
                self.next = *next;
                Some((
                    ArenaHandle {
                        slot: index,
                        generation: *generation,
                    },
                    item,
                ))
            }
            _ => None,
        }
    }
}

/// Fixed-size arena backed by a `heapless::Vec` of `N` slots.
pub type Arena<T, const N: usize> = InnerArena<T, heapless::Vec<Slot<T>, N>>;

/// Heap-backed arena (requires feature `alloc`).
#[cfg(feature = "alloc")]
pub mod alloc {
    use core::marker::PhantomData;

    use super::{InnerArena, Slot};

    /// Heap-allocated arena.
    pub type Arena<T> = InnerArena<T, ::alloc::vec::Vec<Slot<T>>>;

    impl<T> Arena<T> {
        /// Creates an empty arena with the given initial slot capacity.
        pub fn with_capacity(capacity: usize) -> Self {
            Self {
                slots: ::alloc::vec::Vec::with_capacity(capacity),
                occupied: None,
                free: None,
                count: 0,
                _data: PhantomData,
            }
        }
    }
}
