//! What the audio callback is given to fill.

use crate::clock::BlockTime;

/// One period of output, silent until something is written. Every channel is a slice of its own.
pub struct Block<'a> {
    samples: &'a mut [f32],
    frames: usize,
    time: BlockTime,
}

impl<'a> Block<'a> {
    /// A block over `samples`: the channels one after the other, `time.frames` samples each.
    /// Public so that a callback can also be run without a device (tests, rendering to a file).
    /// The samples are silenced here; what does not fill a whole channel is left out.
    pub fn new(samples: &'a mut [f32], time: BlockTime) -> Self {
        let frames = time.frames as usize;
        let whole = if frames == 0 { 0 } else { samples.len() / frames * frames };
        let samples = &mut samples[..whole];
        samples.fill(0.0);
        Self { samples, frames, time }
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    pub fn channels(&self) -> usize {
        self.samples.len().checked_div(self.frames).unwrap_or(0)
    }

    pub fn time(&self) -> &BlockTime {
        &self.time
    }

    /// One channel, or an empty slice if there is no such channel.
    pub fn channel(&mut self, index: usize) -> &mut [f32] {
        let start = index.saturating_mul(self.frames);
        match self.samples.get_mut(start..start.saturating_add(self.frames)) {
            Some(channel) => channel,
            None => &mut [],
        }
    }

    /// All channels at once.
    pub fn split(&mut self) -> impl Iterator<Item = &mut [f32]> {
        self.samples.chunks_exact_mut(self.frames.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(frames: u32) -> BlockTime {
        BlockTime { position: 0, start_ns: 0, observed_ns: 0, frames, sample_rate: 48_000 }
    }

    #[test]
    fn a_block_starts_silent_and_its_channels_do_not_overlap() {
        let mut samples = [9.0f32; 8];
        let mut block = Block::new(&mut samples, time(4));
        assert_eq!((block.frames(), block.channels()), (4, 2));
        assert_eq!(block.channel(1), [0.0; 4]);
        block.channel(1).fill(2.0);
        for (i, channel) in block.split().enumerate() {
            channel[0] = i as f32 + 5.0;
        }
        assert!(block.channel(2).is_empty() && block.channel(usize::MAX).is_empty());
        assert_eq!(samples, [5.0, 0.0, 0.0, 0.0, 6.0, 2.0, 2.0, 2.0]);
    }

    #[test]
    fn a_block_of_no_frames_has_no_channels() {
        let mut samples = [0.0f32; 4];
        let mut block = Block::new(&mut samples, time(0));
        assert_eq!((block.frames(), block.channels(), block.split().count()), (0, 0, 0));
    }
}
