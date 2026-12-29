//! Values on their way to where a parameter was set: no steps, and exactly there in the end.

use crate::GRID;
use dsp_kit::smooth::{coef, follow};

/// Seconds of each of the two poles that round off a jump.
pub const LAG: f64 = 0.004;
const NEAR: f64 = 1e-6;

/// A value that follows a target, looked at once in a grid and drawn as a line in between.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    k: f64,
    /// Between the two poles.
    half: f64,
    from: f64,
    to: f64,
}

impl Glide {
    pub fn new(lag: f64, sample_rate: f64) -> Self {
        Self { k: coef(lag, sample_rate / GRID as f64), half: 0.0, from: 0.0, to: 0.0 }
    }

    /// The next grid begins.
    #[inline]
    pub fn tick(&mut self, target: f64) {
        self.from = self.to;
        if self.half != target || self.to != target {
            self.half = follow(self.half, target, self.k, NEAR);
            self.to = follow(self.to, self.half, self.k, NEAR);
        }
    }

    /// There at once.
    pub fn snap(&mut self, value: f64) {
        (self.half, self.from, self.to) = (value, value, value);
    }

    /// The value at frame `i` of the grid.
    #[inline]
    pub fn at(&self, i: usize) -> f64 {
        if self.from == self.to {
            self.to
        } else {
            self.from + (self.to - self.from) * (i + 1) as f64 / GRID as f64
        }
    }

    /// The value at the end of the grid.
    #[inline]
    pub fn now(&self) -> f64 {
        self.to
    }
}

/// A line from one value to the next in every grid.
#[derive(Clone, Copy, Debug, Default)]
pub struct Slope {
    from: f64,
    to: f64,
}

impl Slope {
    pub fn snap(&mut self, value: f64) {
        (self.from, self.to) = (value, value);
    }

    /// The next grid begins, and ends at `to`.
    #[inline]
    pub fn go(&mut self, to: f64) {
        self.from = self.to;
        self.to = to;
    }

    #[inline]
    pub fn at(&self, i: usize) -> f64 {
        if self.from == self.to {
            self.to
        } else {
            self.from + (self.to - self.from) * (i + 1) as f64 / GRID as f64
        }
    }
}

/// Like [`Slope`], but a piece of a parabola through this end, the last one and the one before. Straight lines bend at
/// every grid, and under a quick movement those bends are a tone at the rate of the grids.
#[derive(Clone, Copy, Debug, Default)]
pub struct Curve {
    before: f64,
    from: f64,
    to: f64,
    /// Two ends are known; until then a piece is straight.
    bent: bool,
}

impl Curve {
    pub fn snap(&mut self, value: f64) {
        (self.before, self.from, self.to, self.bent) = (value, value, value, false);
    }

    #[inline]
    pub fn go(&mut self, to: f64) {
        (self.before, self.from, self.to) = (self.from, self.to, to);
        if !std::mem::replace(&mut self.bent, true) {
            self.before = 2.0 * self.from - to;
        }
    }

    #[inline]
    pub fn at(&self, i: usize) -> f64 {
        let t = (i + 1) as f64 / GRID as f64;
        let bend = self.to - 2.0 * self.from + self.before;
        self.from + (self.to - self.from) * t - 0.5 * bend * t * (1.0 - t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_follows_a_sine_far_better_than_lines_do() {
        // A swing of 6.7 Hz at 44.1 kHz.
        let x = |t: f64| (std::f64::consts::TAU * 6.7 * t / 44_100.0).sin();
        let (mut curve, mut slope, mut most) = (Curve::default(), Slope::default(), [0.0f64; 2]);
        curve.snap(0.0);
        for k in 0..400 {
            let start = (k * GRID) as f64;
            curve.go(x(start + GRID as f64));
            slope.go(x(start + GRID as f64));
            for i in 0..GRID {
                let want = x(start + (i + 1) as f64);
                most[0] = most[0].max((curve.at(i) - want).abs());
                most[1] = most[1].max((slope.at(i) - want).abs());
            }
        }
        assert!(most[0] < 5e-7 && most[1] > 2e-5, "{most:?}");
    }

    #[test]
    fn a_glide_makes_small_steps_and_arrives_exactly() {
        let mut g = Glide::new(LAG, 48_000.0);
        let (mut last, mut ticks) = (0.0, 0);
        while g.now() != 1.0 {
            g.tick(1.0);
            for i in 0..GRID {
                assert!(g.at(i) >= last && g.at(i) - last < 0.01, "{} after {last}", g.at(i));
                last = g.at(i);
            }
            ticks += 1;
            assert!(ticks < 1000);
        }
        assert!(ticks * GRID < 4800, "within a tenth of a second: {ticks}");
    }
}
