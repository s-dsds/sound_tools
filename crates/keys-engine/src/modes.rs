//! Bars that ring: a few modes, each turning in its own circle.

use std::f64::consts::TAU;

/// One mode: displacement `y` and velocity over angular frequency `u`, both in mm.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mode {
    pub y: f64,
    pub u: f64,
    cos: f64,
    sin: f64,
    /// Angular frequency; 0 for a mode too high to be made at this rate.
    pub w: f64,
}

impl Mode {
    /// Tunes it to `hz`, losing 60 dB in `t60` seconds. What it does right now goes on.
    pub fn set(&mut self, hz: f64, t60: f64, rate: f64) {
        let w = TAU * hz;
        // Kicks are given as speed: the circle keeps its speed when the pitch bends.
        if w > 0.0 && self.w > 0.0 {
            self.u *= self.w / w;
        }
        if hz > 0.42 * rate {
            *self = Self::default();
            return;
        }
        let keep = (-6.907_755 / (t60 * rate)).exp();
        let (s, c) = (w / rate).sin_cos();
        (self.w, self.cos, self.sin) = (w, keep * c, keep * s);
    }

    /// Adds `speed` (mm/s) at once.
    #[inline(always)]
    pub fn kick(&mut self, speed: f64) {
        if self.w > 0.0 {
            self.u += speed / self.w;
        }
    }

    #[inline(always)]
    pub fn turn(&mut self) {
        let y = self.cos * self.y + self.sin * self.u;
        self.u = self.cos * self.u - self.sin * self.y;
        self.y = y;
    }

    /// How far it swings, mm.
    pub fn swing(&self) -> f64 {
        self.y.hypot(self.u)
    }
}

/// The first three roots of the clamped bar, and the factor of the second half of its shape.
const ROOTS: [(f64, f64); 3] = [(1.875_104, 0.734_096), (4.694_091, 1.018_467), (7.854_757, 0.999_224)];

/// Shape of mode `n` of a bar clamped at 0 and free at 1, against how far its tip goes (Euler-Bernoulli
/// beam, as in any textbook on vibration).
pub fn shape(n: usize, x: f64) -> f64 {
    let (root, k) = ROOTS[n.min(2)];
    let at = |x: f64| {
        let b = root * x;
        b.cosh() - b.cos() - k * (b.sinh() - b.sin())
    };
    at(x) / at(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_keeps_its_pitch_and_dies_as_told() {
        let mut m = Mode::default();
        m.set(100.0, 0.5, 48_000.0);
        m.kick(TAU * 100.0);
        assert!((m.swing() - 1.0).abs() < 1e-12);
        let mut ups = 0;
        let mut last = m.y;
        for _ in 0..24_000 {
            m.turn();
            ups += usize::from(last < 0.0 && m.y >= 0.0);
            last = m.y;
        }
        assert!((49..=50).contains(&ups), "{ups}");
        assert!((m.swing() - 1e-3).abs() < 1e-5, "{}", m.swing());
    }

    #[test]
    fn the_shapes_are_those_of_a_clamped_bar() {
        for n in 0..3 {
            assert!(shape(n, 0.0).abs() < 1e-9 && (shape(n, 1.0) - 1.0).abs() < 1e-12);
        }
        // Known nodes: 0.783 of the second mode, 0.504 and 0.868 of the third.
        assert!(shape(1, 0.783).abs() < 0.01 && shape(2, 0.504).abs() < 0.01 && shape(2, 0.868).abs() < 0.01);
        assert!(shape(0, 0.4) > 3.0 * shape(0, 0.2));
    }
}
