//! Planar block views.
//!
//! A block stores `channels` channels of `stride` samples each, laid out
//! contiguously. Channel `c` lives at `data[c * stride .. (c + 1) * stride]`.
//! `offset`/`frames` select an active sub-range of every channel without
//! copying, so sample-accurate event splits stay zero-copy.

/// Immutable view over a planar block.
#[derive(Copy, Clone)]
pub struct Block<'a, T> {
    data: &'a [T],
    channels: usize,
    stride: usize,
    offset: usize,
    frames: usize,
}

/// Mutable view over a planar block.
pub struct BlockMut<'a, T> {
    data: &'a mut [T],
    channels: usize,
    stride: usize,
    offset: usize,
    frames: usize,
}

impl<'a, T> Block<'a, T> {
    /// Wrap a planar buffer. `None` unless `channels > 0`, `stride > 0` and
    /// `data.len() == channels * stride`.
    pub fn new(data: &'a [T], channels: usize, stride: usize) -> Option<Self> {
        if channels == 0 || stride == 0 || data.len() != channels * stride {
            return None;
        }
        Some(Self {
            data,
            channels,
            stride,
            offset: 0,
            frames: stride,
        })
    }

    /// Number of channels.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Number of active frames per channel.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// Full per-channel stride.
    pub fn stride(&self) -> usize {
        self.stride
    }

    /// Active samples of channel `c`, or `None` if out of range.
    pub fn channel(&self, c: usize) -> Option<&'a [T]> {
        if c >= self.channels {
            return None;
        }
        let start = c * self.stride + self.offset;
        Some(&self.data[start..start + self.frames])
    }

    /// Active samples of every channel.
    pub fn iter(&self) -> impl Iterator<Item = &'a [T]> + '_ {
        let (offset, frames) = (self.offset, self.frames);
        self.data
            .chunks_exact(self.stride)
            .map(move |ch| &ch[offset..offset + frames])
    }

    /// Zero-copy sub-block over frames `[start, end)` of every channel.
    pub fn range(&self, start: usize, end: usize) -> Option<Block<'a, T>> {
        if start > end || end > self.frames {
            return None;
        }
        Some(Block {
            data: self.data,
            channels: self.channels,
            stride: self.stride,
            offset: self.offset + start,
            frames: end - start,
        })
    }

    /// Entire planar backing slice.
    pub fn as_slice(&self) -> &'a [T] {
        self.data
    }
}

impl<'a, T> BlockMut<'a, T> {
    /// Wrap a planar buffer. `None` unless `channels > 0`, `stride > 0` and
    /// `data.len() == channels * stride`.
    pub fn new(data: &'a mut [T], channels: usize, stride: usize) -> Option<Self> {
        if channels == 0 || stride == 0 || data.len() != channels * stride {
            return None;
        }
        Some(Self {
            data,
            channels,
            stride,
            offset: 0,
            frames: stride,
        })
    }

    /// Number of channels.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Number of active frames per channel.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// Full per-channel stride.
    pub fn stride(&self) -> usize {
        self.stride
    }

    /// Active samples of channel `c`, or `None` if out of range.
    pub fn channel(&self, c: usize) -> Option<&[T]> {
        if c >= self.channels {
            return None;
        }
        let start = c * self.stride + self.offset;
        Some(&self.data[start..start + self.frames])
    }

    /// Mutable active samples of channel `c`, or `None` if out of range.
    pub fn channel_mut(&mut self, c: usize) -> Option<&mut [T]> {
        if c >= self.channels {
            return None;
        }
        let start = c * self.stride + self.offset;
        let end = start + self.frames;
        Some(&mut self.data[start..end])
    }

    /// Active samples of every channel.
    pub fn iter(&self) -> impl Iterator<Item = &[T]> + '_ {
        let (offset, frames) = (self.offset, self.frames);
        self.data
            .chunks_exact(self.stride)
            .map(move |ch| &ch[offset..offset + frames])
    }

    /// Mutable, disjoint active samples of every channel.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut [T]> + '_ {
        let (offset, frames) = (self.offset, self.frames);
        self.data
            .chunks_exact_mut(self.stride)
            .map(move |ch| &mut ch[offset..offset + frames])
    }

    /// Zero-copy sub-block over frames `[start, end)` of every channel.
    pub fn range_mut(&mut self, start: usize, end: usize) -> Option<BlockMut<'_, T>> {
        if start > end || end > self.frames {
            return None;
        }
        Some(BlockMut {
            data: &mut *self.data,
            channels: self.channels,
            stride: self.stride,
            offset: self.offset + start,
            frames: end - start,
        })
    }

    /// Entire planar backing slice.
    pub fn as_slice(&self) -> &[T] {
        self.data
    }

    /// Entire planar backing slice, mutably.
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::{Block, BlockMut};

    #[test]
    fn new_rejects_misaligned_len() {
        let data = [0.0f32; 10];
        assert!(Block::new(&data, 3, 4).is_none()); // 3*4 != 10
    }

    #[test]
    fn new_rejects_zero_stride() {
        assert!(Block::new(&[0.0f32; 0], 0, 0).is_none());
    }

    #[test]
    fn channel_views_are_planar() {
        let data = [0., 1., 2., 3., 4., 5., 6., 7.];
        let b = Block::new(&data, 2, 4).unwrap();
        assert_eq!(b.channels(), 2);
        assert_eq!(b.frames(), 4);
        assert_eq!(b.channel(0), Some(&[0., 1., 2., 3.][..]));
        assert_eq!(b.channel(1), Some(&[4., 5., 6., 7.][..]));
        assert_eq!(b.channel(2), None);
    }

    #[test]
    fn range_selects_frames_per_channel() {
        let data = [0., 1., 2., 3., 4., 5., 6., 7.];
        let b = Block::new(&data, 2, 4).unwrap().range(1, 3).unwrap();
        assert_eq!(b.frames(), 2);
        assert_eq!(b.channel(0), Some(&[1., 2.][..]));
        assert_eq!(b.channel(1), Some(&[5., 6.][..]));
    }

    #[test]
    fn range_rejects_out_of_bounds() {
        let data = [0.0f32; 8];
        let b = Block::new(&data, 2, 4).unwrap();
        assert!(b.range(2, 5).is_none());
        assert!(b.range(3, 2).is_none());
    }

    #[test]
    fn iter_mut_channels_are_disjoint() {
        let mut data = [0.0f32; 8];
        {
            let mut b = BlockMut::new(&mut data, 2, 4).unwrap();
            for (i, ch) in b.iter_mut().enumerate() {
                for s in ch {
                    *s = (i + 1) as f32;
                }
            }
        }
        assert_eq!(data, [1., 1., 1., 1., 2., 2., 2., 2.]);
    }
}
