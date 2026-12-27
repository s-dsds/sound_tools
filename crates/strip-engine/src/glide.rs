//! Values on their way to where a parameter was set: no steps, and exactly there in the end.

use crate::{Frame, GRID};
use dsp_kit::smooth::{coef, follow};

/// Seconds of each of the two poles that round off a jump.
const LAG: f64 = 0.003;
/// Seconds a section takes to fade in or out.
const FADE: f64 = 0.006;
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
    pub fn new(value: f64, sample_rate: f64) -> Self {
        Self { k: coef(LAG, sample_rate / GRID as f64), half: value, from: value, to: value }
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

    #[inline]
    pub fn moves(&self) -> bool {
        self.from != self.to
    }
}

/// A line from one value to the next in every grid.
#[derive(Clone, Copy, Debug)]
pub struct Slope {
    from: f64,
    to: f64,
}

impl Slope {
    pub fn new(value: f64) -> Self {
        Self { from: value, to: value }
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

    #[inline]
    pub fn now(&self) -> f64 {
        self.to
    }
}

/// How much of something is there, fading in and out in a straight line.
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    step: f64,
    from: f64,
    to: f64,
    /// Grids to wait before fading in, until what fades in is ready.
    warm: usize,
    waited: usize,
}

impl Fade {
    /// `ready` frames pass before it fades in.
    pub fn new(ready: usize, sample_rate: f64) -> Self {
        Self { step: GRID as f64 / (FADE * sample_rate), from: 0.0, to: 0.0, warm: ready.div_ceil(GRID), waited: 0 }
    }

    /// The next grid begins. True if there was nothing before and something comes now: time to start
    /// from silence.
    #[inline]
    pub fn tick(&mut self, on: bool) -> bool {
        self.from = self.to;
        let begins = on && self.to == 0.0 && self.waited == 0;
        if on {
            if self.waited < self.warm {
                self.waited += 1;
            } else {
                self.waited = self.warm.max(1);
                self.to = (self.to + self.step).min(1.0);
            }
        } else {
            self.to = (self.to - self.step).max(0.0);
            if self.to == 0.0 {
                self.waited = 0;
            }
        }
        begins
    }

    pub fn snap(&mut self, on: bool) {
        self.to = if on { 1.0 } else { 0.0 };
        self.from = self.to;
        self.waited = if on { self.warm.max(1) } else { 0 };
    }

    #[inline]
    pub fn at(&self, i: usize) -> f64 {
        if self.from == self.to {
            self.to
        } else {
            self.from + (self.to - self.from) * (i + 1) as f64 / GRID as f64
        }
    }

    /// Lets `work` change frames `at..` of the grid, as much as this is there.
    #[inline]
    pub fn blend(&self, x: &mut [Frame], at: usize, work: impl FnOnce(&mut [Frame])) {
        if self.full() {
            work(x);
        } else if self.awake() {
            let mut dry = [[0.0; 2]; GRID];
            let dry = &mut dry[..x.len()];
            dry.copy_from_slice(x);
            work(x);
            for (i, (x, dry)) in x.iter_mut().zip(dry).enumerate() {
                let much = self.at(at + i);
                (0..2).for_each(|ch| x[ch] = dry[ch] + much * (x[ch] - dry[ch]));
            }
        }
    }

    /// There is something to compute: it can be heard, or gets ready to be.
    #[inline]
    pub fn awake(&self) -> bool {
        self.from != 0.0 || self.to != 0.0 || self.waited != 0
    }

    /// Nothing of it can be heard, now or in this grid.
    #[inline]
    pub fn gone(&self) -> bool {
        self.from == 0.0 && self.to == 0.0
    }

    /// All of it is there throughout this grid.
    #[inline]
    pub fn full(&self) -> bool {
        self.from == 1.0 && self.to == 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glide_makes_small_steps_and_arrives_exactly() {
        let mut g = Glide::new(0.0, 48_000.0);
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
        g.tick(1.0);
        assert!(!g.moves() && g.at(3) == 1.0);
    }

    #[test]
    fn a_fade_waits_until_its_section_is_ready() {
        let mut f = Fade::new(33, 48_000.0);
        assert!(!f.tick(false) && !f.awake());
        assert!(f.tick(true), "the first grid says so");
        assert!(f.awake() && f.gone());
        assert!(!f.tick(true), "once");
        f.tick(true);
        assert!(f.gone(), "three grids of 16 are 48 frames");
        f.tick(true);
        assert!(f.at(0) > 0.0);
        (0..100).for_each(|_| assert!(!f.tick(true)));
        assert!(f.full());
        (0..100).for_each(|_| assert!(!f.tick(false)));
        assert!(!f.awake());
        assert!(f.tick(true), "and again the next time");
    }
}
