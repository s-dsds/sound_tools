//! Peaks between the samples: how high the wave itself gets that the samples stand for.

use crate::sinc::{dot, sinc, window, Line};

/// Frames on each side of a gap that say what happens in it, for the limiter.
pub const HALF: usize = 32;
/// Looks into each gap, the sample at its beginning counted.
const LOOKS: usize = 8;

/// `looks - 1` rows of `2 * half` taps: the wave at 1/looks, 2/looks and so on after sample `half - 1`. The
/// window falls only 30 dB: it keeps the band open almost to its end, where a rounder one misses peaks.
fn rows(looks: usize, half: usize) -> Box<[f64]> {
    let mut taps = Vec::with_capacity((looks - 1) * 2 * half);
    for look in 1..looks {
        let place = (half - 1) as f64 + look as f64 / looks as f64;
        let row: Vec<f64> = (0..2 * half).map(|i| sinc(i as f64 - place) * window((i as f64 - place) / half as f64, 30.0)).collect();
        let sum: f64 = row.iter().sum();
        taps.extend(row.iter().map(|t| t / sum));
    }
    taps.into()
}

/// The highest point of one channel in each gap between two samples, as the samples come in.
#[derive(Clone, Debug)]
pub struct Gaps {
    taps: Box<[f64]>,
    line: Line,
    half: usize,
}

impl Default for Gaps {
    fn default() -> Self {
        Self::new(LOOKS, HALF)
    }
}

impl Gaps {
    fn new(looks: usize, half: usize) -> Self {
        Self { taps: rows(looks, half), line: Line::new(2 * half), half }
    }

    /// Takes the next sample; gives the height of the gap that begins [`HALF`] samples before it.
    #[inline]
    pub fn next(&mut self, x: f64) -> f64 {
        self.line.push(x);
        let x = self.line.last();
        self.taps.chunks_exact(2 * self.half).fold(x[self.half - 1].abs(), |m, taps| m.max(dot(taps, x).abs()))
    }

    pub fn clear(&mut self) {
        self.line.clear();
    }
}

/// The true peak of a whole recording, looked at more closely than while playing.
pub fn true_peak(x: &[f32]) -> f64 {
    let mut gaps = Gaps::new(16, 48);
    x.iter().map(|x| f64::from(*x)).chain([0.0; 96]).fold(0.0, |m, x| m.max(gaps.next(x)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn the_peak_of_a_sine_is_found_between_its_samples() {
        // A quarter of the rate, sampled at 45 degrees: every sample is 3 dB under the peak.
        for freq in [0.25, 0.1, 0.4] {
            let x: Vec<f32> = (0..4000)
                .map(|i| {
                    let fade = (f64::from(i.min(3999 - i)) / 500.0).min(1.0);
                    (0.5 * fade * (TAU * (freq * f64::from(i) + 0.125)).sin()) as f32
                })
                .collect();
            let peak = true_peak(&x);
            assert!((peak - 0.5).abs() < 0.004, "{freq}: {peak}");
            let mut gaps = Gaps::default();
            let live = x.iter().fold(0.0f64, |m, x| m.max(gaps.next(f64::from(*x))));
            assert!((live - 0.5).abs() < 0.012, "{freq}: {live} live");
        }
    }

    #[test]
    fn the_gap_belongs_to_the_sample_it_says() {
        let mut gaps = Gaps::default();
        let heights: Vec<f64> = (0..100).map(|i| gaps.next(if i == 40 { 1.0 } else { 0.0 })).collect();
        assert_eq!(heights[40 + HALF], 1.0, "the gap that begins with the sample");
        assert!(heights[39 + HALF] > 0.97 && heights[39 + HALF] < 1.0 && heights[41 + HALF] < 0.3);
    }
}
