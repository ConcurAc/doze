use clap_sys::{
    audio_buffer::clap_audio_buffer,
    process::{
        CLAP_PROCESS_CONTINUE, CLAP_PROCESS_CONTINUE_IF_NOT_QUIET, CLAP_PROCESS_ERROR,
        CLAP_PROCESS_SLEEP, CLAP_PROCESS_TAIL, clap_process_status,
    },
};

use doze_plugin::process::{
    AudioBuffer, AudioBufferError, AudioBus, SampleFormat, Status,
};

/// Audio bus backed by a contiguous CLAP buffer array.
pub struct ClapAudioBus<'h> {
    buffers: &'h [clap_audio_buffer],
    frames: usize,
}

impl<'h> ClapAudioBus<'h> {
    /// Wraps `count` CLAP audio buffers as a borrowable bus.
    ///
    /// A null `buffers` with `count == 0` is legal and yields an empty bus;
    /// otherwise `buffers` must point to `count` valid `clap_audio_buffer`s
    /// valid for `'h`.
    pub fn new(buffers: *const clap_audio_buffer, count: u32, frames: usize) -> Self {
        // A null pointer with a count of zero is legal in CLAP.
        let buffers = if buffers.is_null() || count == 0 {
            &[]
        } else {
            // SAFETY: non-null and non-zero count; per the CLAP host contract
            // `buffers` points to `count` valid `clap_audio_buffer`s for `'h`.
            unsafe { core::slice::from_raw_parts(buffers, count as usize) }
        };

        Self { buffers, frames }
    }

    /// Resolve one buffer, guarding against null pointers.
    ///
    /// `data` yields the requested sample format field; `wrong_format` is
    /// returned when the other format is present instead.
    fn buffer<T>(
        &self,
        index: usize,
        data: impl FnOnce(&clap_audio_buffer) -> *mut *mut T,
        wrong_format: AudioBufferError,
    ) -> Result<AudioBuffer<'_, T>, AudioBufferError>
    where
        T: doze_common::sample::Sample,
    {
        let buffer = self.buffers.get(index).ok_or(AudioBufferError::NotFound)?;
        let data = data(buffer);

        if data.is_null() {
            return Err(if buffer.data32.is_null() && buffer.data64.is_null() {
                AudioBufferError::Null
            } else {
                wrong_format
            });
        }

        // SAFETY: `data` is non-null (checked above) and points to
        // `channel_count` valid channel-pointers for this block; each must
        // reference `frames` valid samples per the CLAP host contract.
        Ok(unsafe {
            AudioBuffer::new(
                core::slice::from_raw_parts_mut(data, buffer.channel_count as usize),
                self.frames,
                buffer.constant_mask,
                buffer.latency,
            )
        })
    }
}

impl AudioBus for ClapAudioBus<'_> {
    fn count(&self) -> usize {
        self.buffers.len()
    }

    fn sample_format(&self) -> SampleFormat {
        // CLAP may populate either pointer; use the first buffer as the signal
        // for which format the host filled this block.
        match self.buffers.first() {
            Some(buffer) if !buffer.data64.is_null() => SampleFormat::F64,
            _ => SampleFormat::F32,
        }
    }

    fn get_f32_buffer(&self, index: usize) -> Result<AudioBuffer<'_, f32>, AudioBufferError> {
        self.buffer(index, |b| b.data32, AudioBufferError::UnsupportedFormat)
    }

    fn get_f64_buffer(&self, index: usize) -> Result<AudioBuffer<'_, f64>, AudioBufferError> {
        self.buffer(index, |b| b.data64, AudioBufferError::UnsupportedFormat)
    }
}

/// Maps a doze processing [`Status`] to its CLAP process status code.
pub fn status_to_clap(status: Status) -> clap_process_status {
    match status {
        Status::Continue => CLAP_PROCESS_CONTINUE,
        Status::ContinueIfNotQuiet => CLAP_PROCESS_CONTINUE_IF_NOT_QUIET,
        Status::Tail => CLAP_PROCESS_TAIL,
        Status::Sleep => CLAP_PROCESS_SLEEP,
        Status::Error => CLAP_PROCESS_ERROR,
    }
}
