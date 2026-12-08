use core::{
    borrow::Borrow,
    ffi::CStr,
    fmt::{Display, Error, Formatter, Result},
    hash::{Hash, Hasher},
};

/// A borrowed identifier over a `&CStr`, used to name extension/vtable IDs at
/// compile time without allocating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeakIdentifier<'i>(&'i CStr);

impl Hash for WeakIdentifier<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bytes().hash(state);
    }
}

impl Borrow<[u8]> for WeakIdentifier<'_> {
    #[inline]
    fn borrow(&self) -> &[u8] {
        self.0.to_bytes()
    }
}

impl AsRef<CStr> for WeakIdentifier<'_> {
    #[inline]
    fn as_ref(&self) -> &CStr {
        self.0
    }
}

impl PartialEq<str> for WeakIdentifier<'_> {
    fn eq(&self, other: &str) -> bool {
        let this_bytes = self.0.to_bytes();
        let other_bytes = other.as_bytes();
        if this_bytes.len() != other_bytes.len() {
            return false;
        }
        this_bytes.iter().zip(other_bytes).all(|(c, s)| c == s)
    }
}

impl<'i> From<&'i CStr> for WeakIdentifier<'i> {
    #[inline]
    fn from(value: &'i CStr) -> Self {
        Self::from_cstr(value)
    }
}

impl Display for WeakIdentifier<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        f.write_str(self.0.to_str().map_err(|_| Error)?)
    }
}

impl<'i> WeakIdentifier<'i> {
    /// The borrowed C string this identifier wraps.
    #[inline]
    pub const fn as_cstr(self) -> &'i CStr {
        self.0
    }

    /// Wraps a borrowed C string as a weak identifier.
    #[inline]
    pub const fn from_cstr(value: &'i CStr) -> Self {
        Self(value)
    }
}

#[cfg(feature = "alloc")]
impl super::strong::StrongIdentifier {
    /// Borrows this owned identifier as a cheap [`WeakIdentifier`].
    #[inline]
    pub fn downgrade<'i>(&'i self) -> WeakIdentifier<'i> {
        WeakIdentifier(self.as_ref())
    }
}
