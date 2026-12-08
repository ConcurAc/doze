use core::borrow::Borrow;

use rapidhash::v3::rapidhash_v3 as hash;

use super::weak::WeakIdentifier;

/// A hashed identifier: a fixed-width digest (typically `u32`) of a string
/// identifier, used where storing the string itself is too costly (e.g. plugin
/// feature IDs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IdentifierHash<T>(T);

impl<T> From<T> for IdentifierHash<T> {
    #[inline]
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl<T: Copy> IdentifierHash<T> {
    /// The underlying hash value.
    #[inline]
    pub fn get(&self) -> T {
        self.0
    }
}

impl<T> AsRef<T> for IdentifierHash<T> {
    #[inline]
    fn as_ref(&self) -> &T {
        &self.0
    }
}

impl<'i> From<WeakIdentifier<'i>> for IdentifierHash<u32> {
    #[inline]
    fn from(value: WeakIdentifier<'i>) -> Self {
        let hash = hash(value.borrow());
        Self(((hash >> size_of::<u32>()) ^ hash) as u32)
    }
}
