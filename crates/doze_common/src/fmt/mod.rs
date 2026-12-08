use core::{
    ffi::CStr,
    fmt::{Result, Write},
};

/// Parameter unit scaling and parsing (Hz, dB, time, distance, …).
pub mod unit;

/// Fixed-capacity UTF-8 message buffer backed by a caller-provided byte slice.
pub struct Message<'b> {
    buf: &'b mut [u8],
    len: usize,
}

impl<'b> Message<'b> {
    /// Wraps `buf` as an empty message.
    pub fn new(buf: &'b mut [u8]) -> Self {
        Self { buf, len: 0 }
    }

    /// Number of bytes written so far.
    pub fn len(&self) -> usize {
        self.len
    }
    /// Total byte capacity of the underlying slice.
    pub fn capacity(&self) -> usize {
        self.buf.len()
    }
    /// Whether nothing has been written yet.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    /// Whether the buffer has no remaining space.
    pub fn is_full(&self) -> bool {
        self.len == self.capacity()
    }
    /// Bytes of capacity still available for writing.
    pub fn remaining(&self) -> usize {
        self.capacity() - self.len
    }

    /// The written bytes as a UTF-8 string.
    pub fn as_str(&self) -> &str {
        // SAFETY: bytes are only appended through `fmt::Write`, which guarantees
        // valid UTF-8, so the written prefix is always well-formed.
        unsafe { core::str::from_utf8_unchecked(&self.buf[..self.len]) }
    }

    /// Resets the message to empty without touching the backing bytes.
    pub fn clear(&mut self) {
        self.len = 0;
    }
}

impl Write for Message<'_> {
    fn write_str(&mut self, s: &str) -> Result {
        let len = s.floor_char_boundary(self.remaining());

        self.buf[self.len..self.len + len].copy_from_slice(&s.as_bytes()[..len]);
        self.len += len;

        if len < s.len() {
            Err(core::fmt::Error)
        } else {
            Ok(())
        }
    }
}

/// Like [`Message`], but reserves the first byte for a null terminator so the
/// written text is always a valid C string.
pub struct NullTermMessage<'b> {
    inner: Message<'b>,
}

impl<'b> NullTermMessage<'b> {
    /// Wraps `buf` as an empty null-terminated message.
    pub fn new(buf: &'b mut [u8]) -> Self {
        if let Some(b) = buf.get_mut(0) {
            *b = 0;
        }
        Self {
            inner: Message::new(buf),
        }
    }
    /// Number of text bytes written (excluding the null terminator).
    pub fn len(&self) -> usize {
        self.inner.len()
    }
    /// Text capacity, which is one less than the buffer length to leave room
    /// for the null terminator.
    pub fn capacity(&self) -> usize {
        self.inner.capacity().saturating_sub(1)
    }
    /// Whether no text has been written yet.
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
    /// Whether the text has filled the available capacity.
    pub fn is_full(&self) -> bool {
        self.inner.len() == self.capacity()
    }
    /// Text bytes still available for writing.
    pub fn remaining(&self) -> usize {
        self.capacity() - self.inner.len()
    }
    /// The written text as a UTF-8 string.
    pub fn as_str(&self) -> &str {
        self.inner.as_str()
    }
    /// Resets to empty, restoring the null terminator at byte 0.
    pub fn clear(&mut self) {
        self.inner.clear();
        if let Some(b) = self.inner.buf.get_mut(0) {
            *b = 0;
        }
    }
    /// The written text as a C string, if the buffer is non-empty.
    pub fn as_cstr(&self) -> Option<&CStr> {
        self.inner
            .buf
            .get(..self.inner.len + 1)
            .and_then(|s| CStr::from_bytes_until_nul(s).ok())
    }
}

impl Write for NullTermMessage<'_> {
    fn write_str(&mut self, s: &str) -> Result {
        let len = s.floor_char_boundary(self.remaining());

        self.inner.buf[self.inner.len..self.inner.len + len].copy_from_slice(&s.as_bytes()[..len]);
        self.inner.len += len;
        // maintain null terminator but skip if slice is empty
        if let Some(b) = self.inner.buf.get_mut(self.inner.len) {
            *b = 0;
        }

        if len < s.len() {
            Err(core::fmt::Error)
        } else {
            Ok(())
        }
    }
}
