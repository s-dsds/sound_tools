//! Where the frames come from.

use sample_kit::SampleData;
use std::ops::Range;
use std::sync::Arc;

/// Whether a read may take its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// For the audio thread: takes what is there, without waiting.
    Live,
    /// For rendering offline: waits until everything is there.
    Waiting,
}

/// Something that a clip can play. All of it may be called from the audio thread, except for reads that wait.
pub trait Sound: Send + Sync {
    /// One or two.
    fn channels(&self) -> usize;

    fn frames(&self) -> i64;

    /// Its own, in Hz.
    fn sample_rate(&self) -> f64;

    /// Fills `out`, one slice for each channel, from the frame `from` on. Before the first frame and after the last
    /// there is silence. Returns how many frames were not ready; they are silent too.
    fn read(&self, from: i64, out: &mut [&mut [f32]], reading: Reading) -> usize;

    /// Whether a live read of these frames would get them all. Frames outside the sound are always ready.
    fn ready(&self, _frames: Range<i64>) -> bool {
        true
    }

    /// Says that these frames will be needed: at once if `urgent`, else in a while. To be said again every few
    /// hundredths of a second for as long as it is true.
    fn want(&self, _frames: Range<i64>, _urgent: bool) {}
}

/// A sound that is in memory as a whole.
pub struct MemorySound(Arc<SampleData>);

impl MemorySound {
    pub fn new(data: Arc<SampleData>) -> Self {
        Self(data)
    }
}

impl Sound for MemorySound {
    fn channels(&self) -> usize {
        self.0.channels().len()
    }

    fn frames(&self) -> i64 {
        self.0.frames() as i64
    }

    fn sample_rate(&self) -> f64 {
        self.0.sample_rate()
    }

    fn read(&self, from: i64, out: &mut [&mut [f32]], _: Reading) -> usize {
        for (i, out) in out.iter_mut().enumerate() {
            let inside = inside(from, out.len(), self.frames());
            out[..inside.start].fill(0.0);
            out[inside.end..].fill(0.0);
            let first = (from + inside.start as i64) as usize;
            match self.0.channels().get(i) {
                Some(channel) if !inside.is_empty() => {
                    let count = inside.len();
                    out[inside].copy_from_slice(&channel[first..first + count]);
                }
                _ => out[inside].fill(0.0),
            }
        }
        0
    }
}

/// No sound at all, for a clip whose file is missing.
pub fn silent() -> Arc<dyn Sound> {
    Arc::new(MemorySound::new(Arc::new(SampleData::new(Vec::new(), 0.0))))
}

/// Which of `len` frames from `from` on lie within a sound of `frames`.
pub(crate) fn inside(from: i64, len: usize, frames: i64) -> Range<usize> {
    let start = from.saturating_neg().clamp(0, len as i64) as usize;
    let end = frames.saturating_sub(from).clamp(start as i64, len as i64) as usize;
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_over_the_edges_is_silent_there() {
        let sound = MemorySound::new(Arc::new(SampleData::new(vec![vec![1.0, 2.0, 3.0], vec![-1.0, -2.0, -3.0]], 8000.0)));
        let read = |from| {
            let (mut left, mut right) = ([9.0; 5], [9.0; 5]);
            assert_eq!(sound.read(from, &mut [&mut left, &mut right], Reading::Live), 0);
            assert_eq!(left, right.map(|x| -x));
            left
        };
        assert_eq!(read(-1), [0.0, 1.0, 2.0, 3.0, 0.0]);
        assert_eq!(read(1), [2.0, 3.0, 0.0, 0.0, 0.0]);
        for outside in [-5, -100, 3, 100, i64::MIN, i64::MAX] {
            assert_eq!(read(outside), [0.0; 5]);
        }
    }

    #[test]
    fn a_missing_sound_reads_as_silence() {
        let sound = silent();
        assert_eq!(sound.frames(), 0);
        let mut out = [9.0; 4];
        sound.read(0, &mut [&mut out], Reading::Live);
        assert_eq!(out, [0.0; 4]);
    }
}
