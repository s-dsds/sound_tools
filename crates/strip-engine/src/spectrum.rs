//! From the last samples to levels per frequency, for a picture. For the editor's side: it takes its time.

use std::f64::consts::TAU;

/// Seconds of sound in one picture.
const SPAN: f64 = 0.085;

pub struct Spectrum {
    sample_rate: f64,
    window: Box<[f32]>,
    /// cos and sin for the transform, half a turn.
    turns: Box<[(f32, f32)]>,
    work: Box<[(f32, f32)]>,
    power: Box<[f32]>,
}

impl Spectrum {
    pub fn new(sample_rate: f64) -> Self {
        let size = ((SPAN * sample_rate) as usize).next_power_of_two().max(256);
        let turn = |i: usize, n: usize| TAU * i as f64 / n as f64;
        Self {
            sample_rate,
            window: (0..size).map(|i| (0.5 - 0.5 * turn(i, size).cos()) as f32).collect(),
            turns: (0..size / 2).map(|i| (turn(i, size).cos() as f32, -turn(i, size).sin() as f32)).collect(),
            work: vec![(0.0, 0.0); size].into(),
            power: vec![0.0; size / 2 + 1].into(),
        }
    }

    /// Samples it wants to see.
    pub fn size(&self) -> usize {
        self.window.len()
    }

    /// Looks at the last [`Self::size`] samples of `x` (missing ones are silence).
    pub fn look(&mut self, x: &[f32]) {
        let n = self.size();
        let x = &x[x.len().saturating_sub(n)..];
        self.work.fill((0.0, 0.0));
        let bits = n.trailing_zeros();
        for (i, (x, w)) in x.iter().zip(&self.window).enumerate() {
            self.work[i.reverse_bits() >> (usize::BITS - bits)] = (x * w, 0.0);
        }
        let mut half = 1;
        while half < n {
            let stride = n / (2 * half);
            for block in self.work.chunks_exact_mut(2 * half) {
                let (a, b) = block.split_at_mut(half);
                for (i, (a, b)) in a.iter_mut().zip(b).enumerate() {
                    let (c, s) = self.turns[i * stride];
                    let t = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                    *b = (a.0 - t.0, a.1 - t.1);
                    *a = (a.0 + t.0, a.1 + t.1);
                }
            }
            half *= 2;
        }
        // A sine of height 1 on a bin has a power of 1.
        let scale = (4.0 / n as f32).powi(2);
        for (p, w) in self.power.iter_mut().zip(&self.work) {
            *p = (w.0 * w.0 + w.1 * w.1) * scale;
        }
    }

    /// The highest level between two frequencies, dB; 0 is a full-scale sine.
    pub fn level(&self, from: f64, to: f64) -> f32 {
        let bin = |f: f64| (f * self.size() as f64 / self.sample_rate).clamp(0.0, (self.power.len() - 1) as f64);
        let (from, to) = (bin(from), bin(to));
        // Between two bins, on the line that joins them.
        let at = |x: f64| {
            let i = x as usize;
            let next = self.power[(i + 1).min(self.power.len() - 1)];
            self.power[i] + (next - self.power[i]) * x.fract() as f32
        };
        let inner = self.power.iter().take(to.floor() as usize + 1).skip(from.ceil() as usize).copied().fold(0.0, f32::max);
        10.0 * inner.max(at(from)).max(at(to)).max(1e-12).log10()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sines_stand_where_they_are_and_as_high_as_they_are() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let mut s = Spectrum::new(rate);
            let x: Vec<f32> = (0..s.size() + 100)
                .map(|i| {
                    let t = TAU * i as f64 / rate;
                    ((t * 1000.0).sin() + 0.01 * (t * 6000.0).sin()) as f32
                })
                .collect();
            s.look(&x);
            assert!(s.level(980.0, 1020.0).abs() < 1.5, "{}", s.level(980.0, 1020.0));
            assert!((s.level(5900.0, 6100.0) + 40.0).abs() < 1.5);
            assert!(s.level(2000.0, 4000.0) < -80.0, "{}", s.level(2000.0, 4000.0));
        }
    }
}
