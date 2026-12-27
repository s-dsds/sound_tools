//! From twice the rate down to the rate.

use std::f64::consts::PI;

/// Taps beside the middle one, on each side: only every other tap of a half-band filter is there.
const SIDE: usize = 16;
/// Samples of history: the whole length of the filter.
const LEN: usize = 4 * SIDE - 1;

/// A half-band low-pass that keeps every second sample. One per channel.
#[derive(Clone)]
pub struct Halver {
    taps: [f32; SIDE],
    /// Written twice, half a length apart, so that the latest `LEN` samples always lie in a row.
    past: [f32; 2 * LEN],
    at: usize,
}

impl Default for Halver {
    fn default() -> Self {
        // A windowed sinc: flat to 20 kHz, 80 dB down at 28 kHz, for 96 kHz.
        let bessel = |x: f64| {
            let (mut sum, mut term) = (1.0, 1.0);
            for k in 1..32 {
                term *= (0.5 * x / f64::from(k)).powi(2);
                sum += term;
            }
            sum
        };
        let mut taps = [0.0; SIDE];
        for (i, tap) in taps.iter_mut().enumerate() {
            let t = (2 * i + 1) as f64;
            let window = bessel(7.9 * (1.0 - (t / (2 * SIDE) as f64).powi(2)).sqrt()) / bessel(7.9);
            *tap = ((0.5 * PI * t).sin() / (PI * t) * window) as f32;
        }
        let sum: f32 = taps.iter().sum();
        taps.iter_mut().for_each(|t| *t *= 0.25 / sum);
        Self { taps, past: [0.0; 2 * LEN], at: 0 }
    }
}

impl Halver {
    fn push(&mut self, x: f32) {
        self.past[self.at] = x;
        self.past[self.at + LEN] = x;
        self.at = (self.at + 1) % LEN;
    }

    /// The next sample from the next two.
    #[inline]
    pub fn next(&mut self, x: [f32; 2]) -> f32 {
        self.push(x[0]);
        self.push(x[1]);
        let past = &self.past[self.at..self.at + LEN];
        let middle = LEN / 2;
        let mut y = 0.5 * past[middle];
        for (i, tap) in self.taps.iter().enumerate() {
            y += tap * (past[middle - 2 * i - 1] + past[middle + 2 * i + 1]);
        }
        y
    }

    pub fn reset(&mut self) {
        self.past = [0.0; 2 * LEN];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn through(hz: f64) -> f32 {
        let mut h = Halver::default();
        let x = |i: usize| (2.0 * PI * hz * i as f64 / 96_000.0).sin() as f32;
        let y: Vec<f32> = (0..9600).map(|i| h.next([x(2 * i), x(2 * i + 1)])).collect();
        (y[200..].iter().map(|v| v * v).sum::<f32>() / (y.len() - 200) as f32).sqrt() * std::f32::consts::SQRT_2
    }

    #[test]
    fn what_is_heard_passes_and_what_would_fold_does_not() {
        for hz in [30.0, 1000.0, 15_000.0, 20_000.0] {
            assert!((through(hz) - 1.0).abs() < 0.02, "{hz} Hz: {}", through(hz));
        }
        for hz in [28_500.0, 35_000.0, 47_000.0] {
            assert!(through(hz) < 1.5e-4, "{hz} Hz: {}", through(hz));
        }
    }
}
