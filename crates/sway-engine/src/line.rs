//! A delay line that is read between its samples while the place moves.
//!
//! The kernel is a sinc of 24 points under a Kaiser window, from a table of 512 places between two samples and a
//! straight line from one place to the next. Why not fewer points: a kernel of 4 or 6 loses highs by an amount that
//! depends on where between two samples it reads. When the delay moves, that loss flutters at the rate at which it
//! passes samples, and every flutter is a tone beside each high note. With 24 points loss and flutter lie over
//! 16 kHz at 44.1 kHz.

use std::f64::consts::PI;

/// Points on each side; no delay may be shorter.
pub const HALF: usize = 12;
const TAPS: usize = 2 * HALF;
const PLACES: usize = 512;
const BETA: f64 = 9.6;

/// The kernel at every place between two samples, oldest sample first.
pub struct Kernel(Vec<[f64; TAPS]>);

fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..40 {
        term *= x * x / 4.0 / (k * k) as f64;
        sum += term;
    }
    sum
}

impl Kernel {
    pub fn new() -> Self {
        let row = |place: usize| {
            let part = place as f64 / PLACES as f64;
            let mut row: [f64; TAPS] = std::array::from_fn(|i| {
                // Samples from the point that is read to the one this tap stands on.
                let x = HALF as f64 - i as f64 - part;
                let sinc = if x.abs() < 1e-12 { 1.0 } else { (PI * x).sin() / (PI * x) };
                let edge = 1.0 - (x / HALF as f64).powi(2);
                sinc * if edge > 0.0 { bessel(BETA * edge.sqrt()) / bessel(BETA) } else { 0.0 }
            });
            let sum: f64 = row.iter().sum();
            row.iter_mut().for_each(|v| *v /= sum);
            row
        };
        Self((0..=PLACES).map(row).collect())
    }
}

/// The last frames of a signal, written twice so that any stretch of them lies in one piece.
pub struct Line {
    buf: Vec<f64>,
    len: usize,
    at: usize,
}

impl Line {
    /// Can be read up to `longest` frames back.
    pub fn new(longest: usize) -> Self {
        let len = longest + HALF + 2;
        Self { buf: vec![0.0; 2 * len], len, at: 0 }
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
    }

    #[inline]
    pub fn push(&mut self, x: f64) {
        self.buf[self.at] = x;
        self.buf[self.at + self.len] = x;
        self.at = if self.at + 1 == self.len { 0 } else { self.at + 1 };
    }

    /// What was pushed so many frames before the last one.
    #[inline]
    pub fn ago(&self, frames: usize) -> f64 {
        self.buf[self.at + self.len - 1 - frames.min(self.len - 1)]
    }

    /// The same between two frames, `HALF - 1` or more.
    #[inline]
    pub fn read(&self, frames: f64, kernel: &Kernel) -> f64 {
        let frames = frames.clamp((HALF - 1) as f64, (self.len - HALF - 2) as f64);
        let whole = frames as usize;
        let place = (frames - whole as f64) * PLACES as f64;
        let row = (place as usize).min(PLACES - 1);
        let part = place - row as f64;
        let newest = self.at + self.len - 1;
        let start = newest - whole - HALF;
        let x: &[f64; TAPS] = self.buf[start..start + TAPS].try_into().unwrap_or(&[0.0; TAPS]);
        let (a, b) = (&kernel.0[row], &kernel.0[row + 1]);
        let mut sum = [0.0; 4];
        for i in 0..TAPS / 4 {
            for (k, sum) in sum.iter_mut().enumerate() {
                let i = 4 * i + k;
                *sum += x[i] * (a[i] + (b[i] - a[i]) * part);
            }
        }
        sum[0] + sum[1] + sum[2] + sum[3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn a_tone_is_read_between_the_samples_as_it_is() {
        let kernel = Kernel::new();
        // The last is 16 kHz at 44.1 kHz.
        for (turns, most) in [(0.001, 3e-6), (0.02, 1e-5), (0.2, 1e-5), (0.3, 3e-5), (0.363, 1e-3)] {
            let mut line = Line::new(300);
            (0..2000).for_each(|i| line.push((TAU * turns * i as f64).sin()));
            for k in 0..500 {
                let frames = 11.0 + 0.577 * k as f64 * 0.9;
                let want = (TAU * turns * (1999.0 - frames)).sin();
                let got = line.read(frames, &kernel);
                assert!((got - want).abs() < most, "{turns} turns a sample, {frames}: {got} for {want}");
            }
        }
    }

    #[test]
    fn whole_frames_are_the_samples_themselves() {
        let (kernel, mut line) = (Kernel::new(), Line::new(40));
        (0..200).for_each(|i| line.push(f64::from(i * i % 17)));
        for ago in 11..40 {
            let want = f64::from((199 - ago) * (199 - ago) % 17);
            assert_eq!(line.ago(ago as usize), want);
            assert!((line.read(f64::from(ago), &kernel) - want).abs() < 1e-12);
        }
        assert_eq!(line.ago(0), f64::from(199 * 199 % 17));
    }
}
