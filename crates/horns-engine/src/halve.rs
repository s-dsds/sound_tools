//! Halves the sample rate: the models run at twice the host's rate, where a steep wave front has
//! room for its partials, and are brought down once, after everything is mixed.

/// Taps on each side of the middle that are not zero (every second one of a half-band filter is).
const SIDE: usize = 16;
/// Values kept: the whole impulse response.
const LEN: usize = 4 * SIDE - 1;
/// What comes out is this many frames of the lower rate late. Notes start that much earlier inside
/// than they are heard: about a third of a millisecond.
pub const DELAY: usize = (LEN - 1) / 4;

/// One channel of a linear-phase half-band low-pass that keeps every second value.
pub struct Halve {
    taps: [f32; SIDE],
    past: [f32; 2 * LEN],
    at: usize,
}

impl Default for Halve {
    fn default() -> Self {
        let mut taps = [0.0f64; SIDE];
        for (i, t) in taps.iter_mut().enumerate() {
            let n = (2 * i + 1) as f64;
            let sinc = (std::f64::consts::FRAC_PI_2 * n).sin() / (std::f64::consts::PI * n);
            // Blackman window over the whole length.
            let x = 0.5 + 0.5 * n / (2 * SIDE) as f64;
            let w = 0.42 - 0.5 * (std::f64::consts::TAU * x).cos() + 0.08 * (2.0 * std::f64::consts::TAU * x).cos();
            *t = sinc * w;
        }
        // Exactly 1 at DC: the middle tap is a half, the others make up the rest.
        let sum: f64 = 2.0 * taps.iter().sum::<f64>();
        Self { taps: taps.map(|t| (t * 0.5 / sum) as f32), past: [0.0; 2 * LEN], at: 0 }
    }
}

impl Halve {
    pub fn reset(&mut self) {
        self.past = [0.0; 2 * LEN];
    }

    #[inline]
    fn push(&mut self, x: f32) {
        self.at = if self.at == 0 { LEN - 1 } else { self.at - 1 };
        // Written twice, so the last LEN values always lie in one piece.
        self.past[self.at] = x;
        self.past[self.at + LEN] = x;
    }

    /// Two values in, one out.
    #[inline]
    pub fn tick(&mut self, a: f32, b: f32) -> f32 {
        self.push(a);
        self.push(b);
        let past = &self.past[self.at..self.at + LEN];
        let middle = LEN / 2;
        let mut sum = 0.5 * past[middle];
        for (i, t) in self.taps.iter().enumerate() {
            sum += t * (past[middle - 2 * i - 1] + past[middle + 2 * i + 1]);
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(cycles_per_input: f64) -> f64 {
        let mut h = Halve::default();
        let at = |i: usize| (std::f64::consts::TAU * cycles_per_input * i as f64).sin() as f32;
        let out: Vec<f32> = (0..4000).map(|i| h.tick(at(2 * i), at(2 * i + 1))).collect();
        // Of the power, as few samples lie on the crests; whole cycles at every frequency below.
        let power = out[1000..].iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / 3000.0;
        10.0 * (2.0 * power).max(1e-18).log10()
    }

    #[test]
    fn it_keeps_what_is_heard_and_stops_what_would_fold_back() {
        for f in [0.001, 0.05, 0.1, 0.18] {
            assert!(level(f).abs() < 0.1, "{f}: {}", level(f));
        }
        for f in [0.32, 0.4, 0.49] {
            assert!(level(f) < -70.0, "{f}: {}", level(f));
        }
    }

    #[test]
    fn a_step_arrives_after_the_stated_delay() {
        let mut h = Halve::default();
        let out: Vec<f32> = (0..64).map(|_| h.tick(1.0, 1.0)).collect();
        let half = out.iter().position(|x| *x >= 0.45).unwrap();
        assert!(half.abs_diff(DELAY) <= 1, "{half}");
        assert!((out[63] - 1.0).abs() < 1e-6);
    }
}
