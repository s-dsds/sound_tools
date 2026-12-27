//! Small helpers: values that move from one point of the grid to the next, and chance.

use crate::GRID;
use dsp_kit::smooth::{coef, follow};

/// A value that follows its target, in a straight line between two points of the grid.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Glide {
    from: f32,
    step: f32,
    now: f64,
    coef: f64,
}

impl Glide {
    /// It covers 63 % of the way in `seconds`.
    pub fn new(seconds: f64, sr: f64) -> Self {
        Self { from: 0.0, step: 0.0, now: 0.0, coef: coef(seconds / GRID as f64, sr) }
    }

    /// Goes there at once.
    pub fn jump(&mut self, to: f32) {
        *self = Self { from: to, step: 0.0, now: f64::from(to), coef: self.coef };
    }

    /// Called at each point of the grid.
    pub fn steer(&mut self, to: f32) {
        self.from = self.now as f32;
        self.now = follow(self.now, f64::from(to), self.coef, 1e-6);
        self.step = (self.now as f32 - self.from) / GRID as f32;
    }

    /// The value `i` frames after the last point of the grid.
    #[inline(always)]
    pub fn at(&self, i: usize) -> f32 {
        self.from + self.step * i as f32
    }

    pub fn now(&self) -> f32 {
        self.now as f32
    }
}

/// Chance that is the same after every reset (xorshift).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Chance(u32);

impl Chance {
    pub const fn new() -> Self {
        Self(0x2f6b_1d35)
    }

    /// 0..1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

pub(crate) fn from_db(db: f32) -> f32 {
    10f32.powf(0.05 * db)
}
