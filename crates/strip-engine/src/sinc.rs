//! Windowed sincs: low-pass filters with straight phase.

use std::f64::consts::PI;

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

/// Kaiser's window: 1 in the middle, small at -1 and 1; it lets `stop` dB of what it should not hear through.
pub fn window(x: f64, stop: f64) -> f64 {
    let beta = 0.1102 * (stop - 8.7);
    if x.abs() >= 1.0 {
        0.0
    } else {
        bessel(beta * (1.0 - x * x).sqrt()) / bessel(beta)
    }
}

pub fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// `len` taps of a low-pass that is half way down at `cutoff` (in cycles per sample), with a sum of 1.
pub fn low_pass(len: usize, cutoff: f64, stop: f64) -> Vec<f64> {
    let middle = 0.5 * (len - 1) as f64;
    let mut taps: Vec<f64> = (0..len)
        .map(|i| {
            let x = i as f64 - middle;
            sinc(2.0 * cutoff * x) * window(x / (middle + 1.0), stop)
        })
        .collect();
    let sum: f64 = taps.iter().sum();
    taps.iter_mut().for_each(|t| *t /= sum);
    taps
}

/// The sum of the products, in lanes a compiler can work on side by side.
#[inline]
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    let mut lanes = [0.0; 4];
    let (a4, b4) = (a.chunks_exact(4), b.chunks_exact(4));
    let rest: f64 = a4.remainder().iter().zip(b4.remainder()).map(|(a, b)| a * b).sum();
    for (a, b) in a4.zip(b4) {
        for i in 0..4 {
            lanes[i] += a[i] * b[i];
        }
    }
    (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]) + rest
}

/// The last `len` values, oldest first, always in one piece.
#[derive(Clone, Debug)]
pub struct Line {
    twice: Box<[f64]>,
    len: usize,
    at: usize,
}

impl Line {
    pub fn new(len: usize) -> Self {
        Self { twice: vec![0.0; 2 * len].into(), len, at: 0 }
    }

    #[inline]
    pub fn push(&mut self, x: f64) {
        self.twice[self.at] = x;
        self.twice[self.at + self.len] = x;
        self.at = if self.at + 1 == self.len { 0 } else { self.at + 1 };
    }

    #[inline]
    pub fn last(&self) -> &[f64] {
        &self.twice[self.at..self.at + self.len]
    }

    pub fn clear(&mut self) {
        self.twice.fill(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_gives_its_last_values_in_order() {
        let mut line = Line::new(5);
        (0..13).for_each(|i| line.push(f64::from(i)));
        assert_eq!(line.last(), [8.0, 9.0, 10.0, 11.0, 12.0]);
        assert_eq!(dot(line.last(), &[1.0, 0.0, 2.0, 0.0, 3.0]), 8.0 + 20.0 + 36.0);
    }

    #[test]
    fn a_low_pass_passes_and_stops() {
        let taps = low_pass(289, 1.0 / 16.0, 90.0);
        let db = |f: f64| {
            let (re, im) = taps.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, t)| {
                let w = 2.0 * PI * f * i as f64;
                (re + t * w.cos(), im + t * w.sin())
            });
            20.0 * f64::hypot(re, im).log10()
        };
        assert!(db(20.0 / 384.0).abs() < 0.01, "{}", db(20.0 / 384.0));
        assert!((db(1.0 / 16.0) + 6.02).abs() < 0.1);
        for f in [28.0, 31.0, 48.0, 100.0, 190.0] {
            assert!(db(f / 384.0) < -88.0, "{f} kHz: {}", db(f / 384.0));
        }
    }
}
