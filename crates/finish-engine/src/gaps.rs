//! Peaks between the samples: how high the wave itself gets that the samples stand for. As in
//! `strip_engine::truepeak`, but asked only as closely as it matters, which costs a fraction.

use std::f64::consts::PI;

/// Frames on each side of a gap that say what happens in it.
pub const HALF: usize = 32;
const SPAN: usize = 2 * HALF;
/// Looks into each gap, the sample at its beginning counted.
const LOOKS: usize = 8;
/// In the middle of a gap or at its ends a wave has at least this much of its height in the gap.
const SEEN: f64 = 0.65;

/// The modified Bessel function the Kaiser window is made of.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-17 {
        term *= (0.5 * x / k).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

/// The wave at a share `look / LOOKS` of the gap after sample `HALF - 1`. The window falls only 30 dB: it
/// keeps the band open almost to its end, where a rounder one misses peaks.
fn row(look: usize) -> [f32; SPAN] {
    const BETA: f64 = 2.347;
    let taps: [f64; SPAN] = std::array::from_fn(|i| {
        let x = i as f64 - (HALF - 1) as f64 - look as f64 / LOOKS as f64;
        let edge = (x / HALF as f64).clamp(-1.0, 1.0);
        (PI * x).sin() / (PI * x) * bessel(BETA * (1.0 - edge * edge).sqrt())
    });
    let sum: f64 = taps.iter().sum();
    taps.map(|t| (t / sum) as f32)
}

#[inline]
fn dot(a: &[f32; SPAN], b: &[f32]) -> f64 {
    let mut lanes = [0.0f32; 8];
    for (a, b) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
        for i in 0..8 {
            lanes[i] += a[i] * b[i];
        }
    }
    f64::from(lanes.iter().sum::<f32>())
}

/// The highest point of one channel in each gap between two samples, as the samples come in.
#[derive(Clone)]
pub struct Gaps {
    /// The look into the middle first.
    rows: Box<[[f32; SPAN]; LOOKS - 1]>,
    /// The last samples twice, so that they always lie in one piece.
    ring: Box<[f32; 2 * SPAN]>,
    at: usize,
}

impl Default for Gaps {
    fn default() -> Self {
        const ORDER: [usize; LOOKS - 1] = [4, 2, 6, 1, 3, 5, 7];
        Self { rows: Box::new(ORDER.map(row)), ring: Box::new([0.0; 2 * SPAN]), at: 0 }
    }
}

impl Gaps {
    /// Takes the next sample; gives the height of the gap that begins [`HALF`] samples before it. A gap that
    /// stays under `matters` may be said to be lower than it is, but never to be over it.
    #[inline]
    pub fn next(&mut self, x: f64, matters: f64) -> f64 {
        let x = x as f32;
        (self.ring[self.at], self.ring[self.at + SPAN]) = (x, x);
        self.at = (self.at + 1) % SPAN;
        let last = &self.ring[self.at..self.at + SPAN];
        let ends = f64::from(last[HALF - 1].abs().max(last[HALF].abs()));
        let high = ends.max(dot(&self.rows[0], last).abs());
        if high < SEEN * matters {
            return high;
        }
        self.rows[1..].iter().fold(high, |high, row| high.max(dot(row, last).abs()))
    }

    pub fn clear(&mut self) {
        self.ring.fill(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn what_matters_is_found_as_well_as_by_looking_everywhere() {
        let mut seed = 9u64;
        for freq in [0.01, 0.1, 0.23, 0.25, 0.37, 0.42] {
            let (mut quick, mut slow) = (Gaps::default(), Gaps::default());
            let (mut top, mut quickly) = (0.0f64, 0.0f64);
            for i in 0..6000 {
                let fade = (f64::from(i.min(5999 - i)) / 500.0).min(1.0);
                let x = 0.5 * fade * (TAU * (freq * f64::from(i) + 0.125)).sin();
                top = top.max(slow.next(x, 0.0));
                quickly = quickly.max(quick.next(x, 0.5));
            }
            assert!((top - 0.5).abs() < 0.01 && quickly == top, "{freq}: {top}, {quickly}");
        }
        // Noise full up to half the rate.
        let (mut quick, mut slow) = (Gaps::default(), Gaps::default());
        let (mut missed, mut over) = (0, 0);
        for _ in 0..200_000 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let x = (seed >> 33) as f64 / (1u64 << 30) as f64 - 1.0;
            let (a, b) = (quick.next(x, 1.0), slow.next(x, 0.0));
            assert!(a <= b);
            over += u32::from(b > 1.0);
            missed += u32::from(a <= 1.0 && b > 1.02);
        }
        assert!(over > 1000 && missed == 0, "{missed} of {over} missed");
    }

    #[test]
    fn the_gap_belongs_to_the_sample_it_says() {
        let mut gaps = Gaps::default();
        let heights: Vec<f64> = (0..100).map(|i| gaps.next(if i == 40 { 1.0 } else { 0.0 }, 0.0)).collect();
        assert_eq!(heights[40 + HALF], 1.0, "the gap that begins with the sample");
        assert!(heights[39 + HALF] == 1.0 && heights[41 + HALF] < 0.3);
    }
}
