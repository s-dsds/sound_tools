//! Which frequencies are in a sound, for drawing and for the tests.

use std::f64::consts::TAU;

/// A Fourier transform of a power of two frames, under a window of F. J. Harris, "On the use of
/// windows for harmonic analysis with the discrete Fourier transform", 1978 (four terms, 92 dB).
pub struct Spectrum {
    window: Vec<f64>,
    turns: Vec<(f64, f64)>,
    data: Vec<(f64, f64)>,
}

impl Spectrum {
    /// `frames` is rounded up to a power of two.
    pub fn new(frames: usize) -> Self {
        let n = frames.next_power_of_two().max(8);
        let at = |i: usize, k: f64| (TAU * k * i as f64 / n as f64).cos();
        let window: Vec<f64> =
            (0..n).map(|i| 0.35875 - 0.48829 * at(i, 1.0) + 0.14128 * at(i, 2.0) - 0.01168 * at(i, 3.0)).collect();
        let turns = (0..n / 2).map(|i| (TAU * i as f64 / n as f64).sin_cos()).map(|(s, c)| (c, -s)).collect();
        Self { window, turns, data: vec![(0.0, 0.0); n] }
    }

    pub fn frames(&self) -> usize {
        self.data.len()
    }

    /// The height of the sine at each multiple of the sample rate over [`Spectrum::frames`], up to half
    /// the rate: 1 for a sine from -1 to 1. Missing frames count as silence.
    pub fn of(&mut self, sound: &[f32]) -> Vec<f32> {
        let n = self.data.len();
        let shift = usize::BITS - n.trailing_zeros();
        for (i, w) in self.window.iter().enumerate() {
            let x = sound.get(i).map_or(0.0, |x| f64::from(*x));
            self.data[i.reverse_bits() >> shift] = (x * w, 0.0);
        }
        let mut size = 2;
        while size <= n {
            let half = size / 2;
            for block in self.data.chunks_exact_mut(size) {
                let (low, high) = block.split_at_mut(half);
                for (k, (a, b)) in low.iter_mut().zip(high).enumerate() {
                    let (c, s) = self.turns[k * (n / size)];
                    let turned = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                    *b = (a.0 - turned.0, a.1 - turned.1);
                    *a = (a.0 + turned.0, a.1 + turned.1);
                }
            }
            size *= 2;
        }
        let scale = 2.0 / self.window.iter().sum::<f64>();
        self.data[..=n / 2].iter().map(|(re, im)| (re.hypot(*im) * scale) as f32).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sine_shows_with_its_height_at_its_place_and_nowhere_else() {
        let mut spectrum = Spectrum::new(4096);
        let sound: Vec<f32> = (0..4096).map(|i| 0.5 * (TAU * 300.0 * f64::from(i) / 4096.0).sin() as f32).collect();
        let heights = spectrum.of(&sound);
        assert_eq!(heights.len(), 2049);
        assert!((heights[300] - 0.5).abs() < 1e-4);
        assert!(heights.iter().enumerate().all(|(i, h)| i.abs_diff(300) < 5 || *h < 2e-5));
    }
}
