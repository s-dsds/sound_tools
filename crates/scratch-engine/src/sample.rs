//! Decoded audio held in memory.

/// A fully decoded sample: one or two planar channels at its own sample rate.
pub struct SampleData {
    channels: Vec<Vec<f32>>,
    sample_rate: f64,
}

impl SampleData {
    /// `channels` beyond the second are dropped; all channels are truncated to the shortest.
    pub fn new(mut channels: Vec<Vec<f32>>, sample_rate: f64) -> Self {
        channels.truncate(2);
        let frames = channels.iter().map(Vec::len).min().unwrap_or(0);
        for c in &mut channels {
            c.truncate(frames);
            c.shrink_to_fit();
        }
        Self { channels, sample_rate: if sample_rate > 0.0 { sample_rate } else { 44_100.0 } }
    }

    pub fn channels(&self) -> &[Vec<f32>] {
        &self.channels
    }

    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.sample_rate
    }
}

/// Min/max pyramid of a sample (mono sum) for drawing a waveform at any zoom.
pub struct Peaks {
    /// `levels[0]` covers [`Peaks::BASE`] frames per entry, each next level 4x more.
    levels: Vec<Vec<[f32; 2]>>,
    frames: usize,
}

impl Peaks {
    pub const BASE: usize = 64;
    const FACTOR: usize = 4;

    pub fn build(sample: &SampleData) -> Self {
        let ch = sample.channels();
        let frames = sample.frames();
        let scale = 1.0 / ch.len().max(1) as f32;
        let mut level: Vec<[f32; 2]> = Vec::with_capacity(frames / Self::BASE + 1);
        let mut start = 0;
        while start < frames {
            let end = (start + Self::BASE).min(frames);
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for i in start..end {
                let v = ch.iter().map(|c| c[i]).sum::<f32>() * scale;
                lo = lo.min(v);
                hi = hi.max(v);
            }
            level.push([lo, hi]);
            start = end;
        }
        let mut levels = vec![level];
        while levels[levels.len() - 1].len() > 512 {
            let prev = &levels[levels.len() - 1];
            let next = prev
                .chunks(Self::FACTOR)
                .map(|c| {
                    c.iter().fold([f32::MAX, f32::MIN], |acc, v| [acc[0].min(v[0]), acc[1].max(v[1])])
                })
                .collect();
            levels.push(next);
        }
        Self { levels, frames }
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    /// Min and max of the frame range `start..end`, using the coarsest level that still gives at
    /// least one entry per `frames_per_px` frames.
    pub fn range(&self, start: f64, end: f64, frames_per_px: f64) -> [f32; 2] {
        if self.frames == 0 || end <= 0.0 || start >= self.frames as f64 || end <= start {
            return [0.0; 2];
        }
        let mut li = 0;
        let mut per = Self::BASE as f64;
        while li + 1 < self.levels.len() && per * Self::FACTOR as f64 <= frames_per_px {
            li += 1;
            per *= Self::FACTOR as f64;
        }
        let level = &self.levels[li];
        let a = ((start.max(0.0) / per) as usize).min(level.len() - 1);
        let b = ((end / per).ceil() as usize).clamp(a + 1, level.len());
        level[a..b].iter().fold([f32::MAX, f32::MIN], |acc, v| [acc[0].min(v[0]), acc[1].max(v[1])])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peaks_cover_the_sample() {
        let n = 100_000;
        let data: Vec<f32> = (0..n).map(|i| if i == 70_000 { 0.9 } else if i == 20_000 { -0.7 } else { 0.0 }).collect();
        let s = SampleData::new(vec![data], 48_000.0);
        let p = Peaks::build(&s);
        assert_eq!(p.frames(), n);
        for per_px in [1.0, 100.0, 5000.0] {
            let [lo, hi] = p.range(0.0, n as f64, per_px);
            assert_eq!((lo, hi), (-0.7, 0.9));
            let [lo, hi] = p.range(0.0, 10_000.0, per_px);
            assert!(lo >= -0.7 && hi <= 0.9);
        }
        assert_eq!(p.range(60_000.0, 80_000.0, 64.0)[1], 0.9);
        assert_eq!(p.range(5.0, 2.0, 1.0), [0.0; 2]);
    }

    #[test]
    fn uneven_channels_are_truncated() {
        let s = SampleData::new(vec![vec![0.0; 10], vec![0.0; 7], vec![0.0; 3]], 0.0);
        assert_eq!(s.frames(), 7);
        assert_eq!(s.channels().len(), 2);
        assert_eq!(s.sample_rate(), 44_100.0);
    }
}
