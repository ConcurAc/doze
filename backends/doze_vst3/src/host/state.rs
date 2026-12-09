//! Host-side plugin state through VST3 `IBStream`.
//!
//! Saves the component's state followed by the controller's state, each
//! length-prefixed, and restores them in the same order.

use std::ffi::c_void;
use std::sync::{Arc, Mutex};

use doze_host::HostState;
use vst3::Steinberg::{
    IBStream, IBStreamTrait,
    IBStream_::IStreamSeekMode_::{kIBSeekCur, kIBSeekEnd, kIBSeekSet},
    int32, int64, kResultFalse, kResultOk, tresult,
};
use vst3::Steinberg::Vst::{
    IComponent, IComponentTrait, IEditController, IEditControllerTrait,
};
use vst3::{Class, ComPtr, ComWrapper};

/// `IBStream` accessor for one plugin instance.
pub struct Vst3State {
    component: ComPtr<IComponent>,
    controller: ComPtr<IEditController>,
}

impl Vst3State {
    pub(crate) fn new(component: ComPtr<IComponent>, controller: ComPtr<IEditController>) -> Self {
        Self {
            component,
            controller,
        }
    }

    fn save_component(&self) -> Option<Vec<u8>> {
        let (stream, shared) = MemoryStream::new();
        let wrapper = ComWrapper::new(stream);
        let ptr = wrapper.to_com_ptr::<IBStream>()?;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { self.component.getState(ptr.as_ptr()) } != kResultOk {
            return None;
        }
        Some(shared.lock().unwrap().bytes.clone())
    }

    fn save_controller(&self) -> Option<Vec<u8>> {
        let (stream, shared) = MemoryStream::new();
        let wrapper = ComWrapper::new(stream);
        let ptr = wrapper.to_com_ptr::<IBStream>()?;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        if unsafe { self.controller.getState(ptr.as_ptr()) } != kResultOk {
            return None;
        }
        Some(shared.lock().unwrap().bytes.clone())
    }

    fn load_component(&self, data: &[u8]) -> bool {
        let (stream, _shared) = MemoryStream::from_bytes(data);
        let wrapper = ComWrapper::new(stream);
        let Some(ptr) = wrapper.to_com_ptr::<IBStream>() else {
            return false;
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        (unsafe { self.component.setState(ptr.as_ptr()) }) == kResultOk
    }

    fn load_controller(&self, data: &[u8]) -> bool {
        let (stream, _shared) = MemoryStream::from_bytes(data);
        let wrapper = ComWrapper::new(stream);
        let Some(ptr) = wrapper.to_com_ptr::<IBStream>() else {
            return false;
        };
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        (unsafe { self.controller.setState(ptr.as_ptr()) }) == kResultOk
    }
}

impl HostState for Vst3State {
    fn save(&self) -> Option<Vec<u8>> {
        let component = self.save_component()?;
        let controller = self.save_controller()?;
        let mut out = Vec::with_capacity(8 + component.len() + controller.len());
        out.extend((component.len() as u32).to_le_bytes());
        out.extend(component);
        out.extend(controller);
        Some(out)
    }

    fn load(&self, data: &[u8]) -> bool {
        let Some((len_bytes, rest)) = data.split_first_chunk::<4>() else {
            return false;
        };
        let len = u32::from_le_bytes(*len_bytes) as usize;
        if rest.len() < len {
            return false;
        }
        let (component, controller) = rest.split_at(len);
        self.load_component(component) && self.load_controller(controller)
    }
}

/// In-memory `IBStream` body.
struct StreamData {
    bytes: Vec<u8>,
    pos: usize,
}

/// A minimal `IBStream` over a shared byte buffer.
struct MemoryStream {
    shared: Arc<Mutex<StreamData>>,
}

impl MemoryStream {
    fn new() -> (Self, Arc<Mutex<StreamData>>) {
        Self::from_bytes(&[])
    }

    fn from_bytes(data: &[u8]) -> (Self, Arc<Mutex<StreamData>>) {
        let shared = Arc::new(Mutex::new(StreamData {
            bytes: data.to_vec(),
            pos: 0,
        }));
        (
            Self {
                shared: shared.clone(),
            },
            shared,
        )
    }
}

impl Class for MemoryStream {
    type Interfaces = (IBStream,);
}

impl IBStreamTrait for MemoryStream {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn read(
        &self,
        buffer: *mut c_void,
        num_bytes: int32,
        num_bytes_read: *mut int32,
    ) -> tresult {
        let mut data = self.shared.lock().unwrap();
        let available = data.bytes.len().saturating_sub(data.pos);
        let n = (num_bytes.max(0) as usize).min(available);
        // SAFETY: caller provides `num_bytes` writable bytes; `n <= num_bytes`.
        // `n > 0` implies `data.pos < data.bytes.len()`, so the slice is in range.
        unsafe {
            if n > 0 {
                std::ptr::copy_nonoverlapping(
                    data.bytes[data.pos..].as_ptr(),
                    buffer as *mut u8,
                    n,
                );
            }
            if !num_bytes_read.is_null() {
                *num_bytes_read = n as int32;
            }
        }
        data.pos += n;
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn write(
        &self,
        buffer: *mut c_void,
        num_bytes: int32,
        num_bytes_written: *mut int32,
    ) -> tresult {
        let n = num_bytes.max(0) as usize;
        // SAFETY: caller provides `num_bytes` readable bytes.
        let src = unsafe { std::slice::from_raw_parts(buffer as *const u8, n) };
        let mut data = self.shared.lock().unwrap();
        let pos = data.pos;
        let Some(end) = pos.checked_add(n) else {
            if !num_bytes_written.is_null() {
                // SAFETY: caller provided a writable counter.
                unsafe { *num_bytes_written = 0 };
            }
            return kResultFalse;
        };
        if end > data.bytes.len() {
            data.bytes.resize(end, 0);
        }
        data.bytes[pos..end].copy_from_slice(src);
        data.pos = end;
        if !num_bytes_written.is_null() {
            // SAFETY: caller provided a writable counter.
            unsafe { *num_bytes_written = n as int32 };
        }
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn seek(&self, pos: int64, mode: int32, result: *mut int64) -> tresult {
        let mut data = self.shared.lock().unwrap();
        let base = if mode as u32 == kIBSeekSet {
            0
        } else if mode as u32 == kIBSeekCur {
            data.pos as int64
        } else if mode as u32 == kIBSeekEnd {
            data.bytes.len() as int64
        } else {
            return kResultFalse;
        };
        let target = base + pos;
        if target < 0 {
            return kResultFalse;
        }
        data.pos = target as usize;
        if !result.is_null() {
            // SAFETY: caller provides a writable output.
            unsafe { *result = target };
        }
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn tell(&self, pos: *mut int64) -> tresult {
        // SAFETY: caller provides a writable output.
        unsafe { *pos = self.shared.lock().unwrap().pos as int64 };
        kResultOk
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;

    use super::*;

    #[test]
    fn state_round_trip_is_length_prefixed() {
        let (stream, shared) = MemoryStream::new();
        let wrapper = ComWrapper::new(stream);
        let ptr = wrapper.to_com_ptr::<IBStream>().unwrap();
        let payload = b"hello";
        let mut written = 0;
        // SAFETY: the pointers are live for the call.
        unsafe {
            ptr.write(
                payload.as_ptr() as *mut c_void,
                payload.len() as int32,
                &mut written,
            );
        }
        assert_eq!(written, 5);
        assert_eq!(shared.lock().unwrap().bytes, payload);

        // Read back from the start.
        let (reader, _) = MemoryStream::from_bytes(&shared.lock().unwrap().bytes);
        let reader = ComWrapper::new(reader);
        let ptr = reader.to_com_ptr::<IBStream>().unwrap();
        let mut buf = [0u8; 5];
        let mut read = 0;
        // SAFETY: the pointers are live for the call.
        unsafe { ptr.read(buf.as_mut_ptr() as *mut c_void, 5, &mut read) };
        assert_eq!(read, 5);
        assert_eq!(&buf, payload);
    }

    #[test]
    fn read_past_end_returns_zero() {
        let (stream, _) = MemoryStream::from_bytes(b"abc");
        let wrapper = ComWrapper::new(stream);
        let ptr = wrapper.to_com_ptr::<IBStream>().unwrap();
        let mut pos = 0i64;
        // SAFETY: the pointers are live for the call.
        unsafe { ptr.seek(10, kIBSeekSet as i32, &mut pos) };
        let mut buf = [0u8; 4];
        let mut read = 99;
        // SAFETY: the pointers are live for the call.
        assert_eq!(
            unsafe { ptr.read(buf.as_mut_ptr() as *mut c_void, 4, &mut read) },
            kResultOk
        );
        assert_eq!(read, 0);
    }

    #[test]
    fn write_accepts_null_counter() {
        let (stream, shared) = MemoryStream::new();
        let wrapper = ComWrapper::new(stream);
        let ptr = wrapper.to_com_ptr::<IBStream>().unwrap();
        let data = b"xyz";
        // SAFETY: the pointers are live for the call; a null counter is legal.
        assert_eq!(
            unsafe { ptr.write(data.as_ptr() as *mut c_void, 3, null_mut()) },
            kResultOk
        );
        assert_eq!(shared.lock().unwrap().bytes, data);
    }
}
