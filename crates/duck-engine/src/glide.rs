//! Values on their way to where a parameter was set: no steps, and exactly there in the end.

use crate::GRID;
use dsp_kit::smooth::{coef, follow};

const NEAR: f64 = 1e-6;

/// A value that follows a target through two poles, looked at once in a grid and drawn as a line in between.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    k: f64,
    /// Between the two poles.
    half: f64,
    from: f64,
    to: f64,
}

impl Glide {
    /// `lag` in seconds, for each of the two poles.
    pub fn new(value: f64, lag: f64, sample_rate: f64) -> Self {
        Self { k: coef(lag, sample_rate / GRID as f64), half: value, from: value, to: value }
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
