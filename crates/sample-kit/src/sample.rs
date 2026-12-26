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

    /// The channels themselves, for changing them without a copy.
    pub fn into_channels(self) -> Vec<Vec<f32>> {
        self.channels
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

    /// Mono mix at frame `i`; frames outside the sample are silent.
    fn mono(&self, i: i64) -> f32 {
        let scale = 1.0 / self.channels.len().max(1) as f32;
        match usize::try_from(i) {
            Ok(i) if i < self.frames() => self.channels.iter().map(|c| c[i]).sum::<f32>() * scale,
            _ => 0.0,
        }
    }

    /// Mono mix of the linearly interpolated signal at frame position `x`.
    fn mono_at(&self, x: f64) -> f32 {
        let i = x.floor();
        let f = (x - i) as f32;
        let a = self.mono(i as i64);
        if f == 0.0 {
            a
        } else {
            a + (self.mono(i as i64 + 1) - a) * f
        }
    }

    /// Min and max of the mono mix, linearly interpolated, over the frame interval `start..end`.
    ///
    /// Adjacent intervals share their edge value, so below one frame per pixel a drawn band
    /// closes up into a continuous line instead of leaving gaps.
    pub fn range(&self, start: f64, end: f64) -> [f32; 2] {
        if self.frames() == 0 || !(end >= start) || !start.is_finite() || !end.is_finite() {
            return [0.0; 2];
        }
        let (a, b) = (self.mono_at(start), self.mono_at(end));
        let (mut lo, mut hi) = (a.min(b), a.max(b));
        let first = (start.floor() as i64 + 1).max(0);
        let last = (end.ceil() as i64 - 1).min(self.frames() as i64 - 1);
        for k in first..=last {
            let v = self.mono(k);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        [lo, hi]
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
        Self::from_base(level, frames)
    }

    /// The pyramid over a finished first level.
    pub(crate) fn from_base(level: Vec<[f32; 2]>, frames: usize) -> Self {
        let mut levels = vec![level];
        while levels[levels.len() - 1].len() > 512 {
            let next = levels[levels.len() - 1].chunks(Self::FACTOR).map(Self::join).collect();
            levels.push(next);
        }
        Self { levels, frames }
    }

    fn join(entries: &[[f32; 2]]) -> [f32; 2] {
        entries.iter().fold([f32::MAX, f32::MIN], |acc, v| [acc[0].min(v[0]), acc[1].max(v[1])])
    }

    pub(crate) fn base(&self) -> &[[f32; 2]] {
        &self.levels[0]
    }

    /// Replaces the entries of the first level from `first` on, and what the other levels say of them.
    pub(crate) fn replace_base(&mut self, first: usize, entries: &[[f32; 2]]) {
        let (mut from, mut to) = (first, first + entries.len());
        self.levels[0][from..to].copy_from_slice(entries);
        for li in 1..self.levels.len() {
            (from, to) = (from / Self::FACTOR, to.div_ceil(Self::FACTOR));
            let (below, level) = self.levels.split_at_mut(li);
            for i in from..to {
                let children = &below[li - 1][i * Self::FACTOR..];
                level[0][i] = Self::join(&children[..children.len().min(Self::FACTOR)]);
            }
        }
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

    fn ramp(n: usize) -> SampleData {
        SampleData::new(vec![(0..n).map(|i| i as f32).collect()], 48_000.0)
    }

    #[test]
    fn range_interpolates_between_frames() {
        let s = ramp(100);
        assert_eq!(s.range(10.25, 10.5), [10.25, 10.5]);
        assert_eq!(s.range(10.5, 10.5), [10.5, 10.5]);
        // Whole frames strictly inside count; the edges are interpolated.
        assert_eq!(s.range(10.5, 13.25), [10.5, 13.25]);
        assert_eq!(s.range(10.0, 12.0), [10.0, 12.0]);
        // An impulse shows up as a peak between its neighbours, not just at its own frame.
        let mut d = vec![0.0; 50];
        d[20] = 1.0;
        let s = SampleData::new(vec![d], 48_000.0);
        assert_eq!(s.range(19.5, 20.5), [0.5, 1.0]);
        assert_eq!(s.range(19.25, 19.5), [0.25, 0.5]);
        assert_eq!(s.range(5.0, 6.0), [0.0, 0.0]);
    }

    #[test]
    fn range_matches_brute_force_on_whole_frames() {
        let data: Vec<f32> = (0..500).map(|i| ((i * 37 % 101) as f32 - 50.0) / 50.0).collect();
        let s = SampleData::new(vec![data.clone()], 44_100.0);
        for (a, b) in [(0usize, 1usize), (3, 3), (10, 74), (100, 499), (0, 499)] {
            let want = data[a..=b].iter().fold([f32::MAX, f32::MIN], |m, v| [m[0].min(*v), m[1].max(*v)]);
            assert_eq!(s.range(a as f64, b as f64), want, "{a}..{b}");
        }
    }

    #[test]
    fn range_mixes_channels_like_the_peaks() {
        let s = SampleData::new(vec![vec![1.0, 0.0, 0.5], vec![0.0, 1.0, 0.5]], 48_000.0);
        assert_eq!(s.range(0.0, 2.0), [0.5, 0.5]);
        assert_eq!(s.range(0.0, 0.0), [0.5, 0.5]);
        let p = Peaks::build(&s);
        assert_eq!(p.range(0.0, 3.0, 1.0), [0.5, 0.5]);
    }

    #[test]
    fn range_outside_and_empty() {
        let s = ramp(10);
        assert_eq!(s.range(-5.0, -2.0), [0.0; 2]);
        assert_eq!(s.range(20.0, 30.0), [0.0; 2]);
        // Past the last frame the signal fades to silence.
        assert_eq!(s.range(8.5, 10.5), [0.0, 9.0]);
        assert_eq!(s.range(-3.0, 3.0), [0.0, 3.0]);
        assert_eq!(s.range(5.0, 2.0), [0.0; 2]);
        assert_eq!(s.range(f64::NAN, 2.0), [0.0; 2]);
        let empty = SampleData::new(vec![], 48_000.0);
        assert_eq!(empty.range(0.0, 10.0), [0.0; 2]);
    }

    #[test]
    fn uneven_channels_are_truncated() {
        let s = SampleData::new(vec![vec![0.0; 10], vec![0.0; 7], vec![0.0; 3]], 0.0);
        assert_eq!(s.frames(), 7);
        assert_eq!(s.channels().len(), 2);
        assert_eq!(s.sample_rate(), 44_100.0);
    }
}
