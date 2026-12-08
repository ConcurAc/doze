//! Audio bus adapted from a VST3 `AudioBusBuffers` array.

use doze_plugin::process::{AudioBuffer, AudioBufferError, AudioBus, SampleFormat};
use vst3::Steinberg::Vst::{AudioBusBuffers, SymbolicSampleSizes_};

/// Audio bus backed by one VST3 block's input or output buffers.
pub struct Vst3AudioBus<'h> {
    buses: &'h [AudioBusBuffers],
    format: SampleFormat,
    frames: usize,
}

impl<'h> Vst3AudioBus<'h> {
    /// # Safety
    /// `buses` must point to `count` valid `AudioBusBuffers` whose channel
    /// pointers match the block described by `symbol`.
    pub unsafe fn new(
        buses: *mut AudioBusBuffers,
        count: i32,
        symbol: i32,
        frames: usize,
    ) -> Self {
        let buses = if buses.is_null() || count <= 0 {
            &[]
        } else {
            // SAFETY: `buses` is non-null and `count` descriptors are valid per
            // the caller contract; the slice borrows them for `'h`.
            unsafe { core::slice::from_raw_parts(buses, count as usize) }
        };
        let format = if symbol == SymbolicSampleSizes_::kSample64 as i32 {
            SampleFormat::F64
        } else {
            SampleFormat::F32
        };
        Self {
            buses,
            format,
            frames,
        }
    }

    fn buffer<T: doze_common::sample::Sample>(
        &self,
        index: usize,
        format: SampleFormat,
        channels: impl FnOnce(&AudioBusBuffers) -> *mut *mut T,
    ) -> Result<AudioBuffer<'_, T>, AudioBufferError> {
        if self.format != format {
            return Err(AudioBufferError::UnsupportedFormat);
        }
        let bus = self.buses.get(index).ok_or(AudioBufferError::NotFound)?;
        let channels = channels(bus);
        if channels.is_null() {
            return Err(AudioBufferError::Null);
        }
        // SAFETY: `channels` is non-null and points to `numChannels` valid
        // channel pointers for this block (checked above).
        let channels = unsafe { core::slice::from_raw_parts(channels, bus.numChannels as usize) };
        // SAFETY: each channel pointer references `frames` valid samples per the
        // VST3 process contract.
        Ok(unsafe { AudioBuffer::new(channels, self.frames, 0, 0) })
    }
}

impl AudioBus for Vst3AudioBus<'_> {
    fn count(&self) -> usize {
        self.buses.len()
    }

    fn sample_format(&self) -> SampleFormat {
        self.format
    }

    fn get_f32_buffer(&self, index: usize) -> Result<AudioBuffer<'_, f32>, AudioBufferError> {
        // SAFETY: reading the active union member selected by `self.format`.
        self.buffer(index, SampleFormat::F32, |bus| unsafe {
            bus.__field0.channelBuffers32
        })
    }

    fn get_f64_buffer(&self, index: usize) -> Result<AudioBuffer<'_, f64>, AudioBufferError> {
        // SAFETY: reading the active union member selected by `self.format`.
        self.buffer(index, SampleFormat::F64, |bus| unsafe {
            bus.__field0.channelBuffers64
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bus(channels: *mut *mut (), num_channels: i32) -> AudioBusBuffers {
        AudioBusBuffers {
            numChannels: num_channels,
            silenceFlags: 0,
            __field0: vst3::Steinberg::Vst::AudioBusBuffers__type0 {
                channelBuffers32: channels as *mut *mut f32,
            },
        }
    }

    #[test]
    fn reads_both_sample_formats() {
        let mut left = [0.0f32; 4];
        let mut right = [0.0f32; 4];
        let mut channels = [left.as_mut_ptr(), right.as_mut_ptr()];
        let mut buses = [bus(channels.as_mut_ptr() as *mut *mut (), 2)];

        // SAFETY: `buses` and the channel arrays are valid for this test block.
        let audio = unsafe {
            Vst3AudioBus::new(
                buses.as_mut_ptr(),
                1,
                SymbolicSampleSizes_::kSample32 as i32,
                4,
            )
        };
        assert_eq!(audio.sample_format(), SampleFormat::F32);
        assert_eq!(audio.count(), 1);
        assert!(audio.get_f32_buffer(0).is_ok());
        assert!(matches!(
            audio.get_f64_buffer(0),
            Err(AudioBufferError::UnsupportedFormat)
        ));

        let mut left = [0.0f64; 4];
        let mut right = [0.0f64; 4];
        let mut channels = [left.as_mut_ptr(), right.as_mut_ptr()];
        let mut buses = [AudioBusBuffers {
            numChannels: 2,
            silenceFlags: 0,
            __field0: vst3::Steinberg::Vst::AudioBusBuffers__type0 {
                channelBuffers64: channels.as_mut_ptr(),
            },
        }];

        // SAFETY: `buses` and the channel arrays are valid for this test block.
        let audio = unsafe {
            Vst3AudioBus::new(
                buses.as_mut_ptr(),
                1,
                SymbolicSampleSizes_::kSample64 as i32,
                4,
            )
        };
        assert_eq!(audio.sample_format(), SampleFormat::F64);
        assert!(audio.get_f64_buffer(0).is_ok());
    }
}
