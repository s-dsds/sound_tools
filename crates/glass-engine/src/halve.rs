//! From twice the rate down to the rate.

use std::f64::consts::PI;

/// Taps beside the middle one, on each side: only every other tap of a half-band filter is there.
const SIDE: usize = 32;
/// Samples of history: the whole length of the filter.
pub const LEN: usize = 4 * SIDE - 1;
/// Samples of the lower rate from input to output.
pub const LATE: usize = SIDE - 1;
/// Pairs of samples kept.
const PAIRS: usize = 2 * SIDE;

/// A half-band low-pass that keeps every second sample. One per channel.
#[derive(Clone)]
pub struct Halver {
    taps: [f32; PAIRS],
    /// The second sample of each pair: what meets the taps. Written twice, a length apart, so that the
    /// latest always lie in a row.
    seconds: [f32; 2 * PAIRS],
    /// The first: only one of them counts, in the middle.
    firsts: [f32; PAIRS],
    at: usize,
}

impl Default for Halver {
    fn default() -> Self {
        // A sinc in a Kaiser window: at 44.1 kHz flat to 20 kHz, and 90 dB down from 24.1 kHz, which would fold to 20.
        const SHAPE: f64 = 8.96;
        let bessel = |x: f64| {
            let (mut sum, mut term) = (1.0, 1.0);
            for k in 1..40 {
                term *= (0.5 * x / f64::from(k)).powi(2);
                sum += term;
            }
            sum
        };
        let mut taps = [0.0f64; SIDE];
        for (i, tap) in taps.iter_mut().enumerate() {
            let t = (2 * i + 1) as f64;
            let window = bessel(SHAPE * (1.0 - (t / (2 * SIDE) as f64).powi(2)).sqrt()) / bessel(SHAPE);
            *tap = (0.5 * PI * t).sin() / (PI * t) * window;
        }
        let sum: f64 = taps.iter().sum();
        let tap = |i: usize| if i < SIDE { taps[SIDE - 1 - i] } else { taps[i - SIDE] };
        Self {
            taps: std::array::from_fn(|i| (tap(i) * 0.25 / sum) as f32),
            seconds: [0.0; 2 * PAIRS],
            firsts: [0.0; PAIRS],
            at: 0,
        }
    }
}

impl Halver {
    /// The next sample from the next two.
    #[inline]
    pub fn next(&mut self, x: [f32; 2]) -> f32 {
        const LANES: usize = 8;
        self.firsts[self.at] = x[0];
        (self.seconds[self.at], self.seconds[self.at + PAIRS]) = (x[1], x[1]);
        self.at = (self.at + 1) % PAIRS;
        // Of the pairs kept, the first of the one in the middle stands between the two rows of taps.
        let middle = self.firsts[(self.at + SIDE) % PAIRS];
        let past = &self.seconds[self.at..self.at + PAIRS];
        let mut sums = [0.0f32; LANES];
        for (taps, past) in self.taps.chunks_exact(LANES).zip(past.chunks_exact(LANES)) {
            for lane in 0..LANES {
                sums[lane] += taps[lane] * past[lane];
            }
        }
        0.5 * middle + sums.iter().sum::<f32>()
    }

    pub fn reset(&mut self) {
        (self.seconds, self.firsts, self.at) = ([0.0; 2 * PAIRS], [0.0; PAIRS], 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level of a sine at `hz` behind it, in dB, for the double rate given.
    fn through(hz: f64, rate: f64) -> f64 {
        let mut h = Halver::default();
        let x = |i: usize| (2.0 * PI * hz * i as f64 / rate).sin() as f32;
        let y: Vec<f32> = (0..9600).map(|i| h.next([x(2 * i), x(2 * i + 1)])).collect();
        let power = y[200..].iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / (y.len() - 200) as f64;
        10.0 * (2.0 * power).max(1e-20).log10()
    }

    #[test]
    fn what_is_heard_passes_and_what_would_fold_into_it_does_not() {
        for rate in [88_200.0, 96_000.0] {
            for hz in [300.0, 1000.0, 15_000.0, 20_000.0] {
                assert!(through(hz, rate).abs() < 0.02, "{hz} Hz at {rate}: {}", through(hz, rate));
            }
            for hz in [0.5 * rate - 19_900.0, 35_000.0, 43_000.0] {
                assert!(through(hz, rate) < -88.0, "{hz} Hz at {rate}: {}", through(hz, rate));
            }
        }
    }
}
