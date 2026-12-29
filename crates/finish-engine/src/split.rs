//! Three bands that add up to the same level at every frequency: splits of the fourth order after
//! Linkwitz and Riley. The low band is turned as the upper split turns the other two, or it would not fit
//! them any more.

use crate::glide::Glide;
use crate::params::{Settings, HIGH_SPLIT, LOW_SPLIT};
use crate::{flush, Frame, GRID};
use std::f64::consts::{PI, SQRT_2};

/// Two poles without a peak, in the trapezoidal form (after Zavalishin and Simper).
#[derive(Clone, Copy, Default)]
struct Poles {
    one: Frame,
    two: Frame,
}

impl Poles {
    /// The low, the high and the turned output.
    #[inline(always)]
    fn step(&mut self, [a1, a2, a3]: [f64; 3], x: Frame) -> [Frame; 3] {
        let mut out = [[0.0; 2]; 3];
        for ch in 0..2 {
            let v3 = x[ch] - self.two[ch];
            let v1 = a1 * self.one[ch] + a2 * v3;
            let v2 = self.two[ch] + a2 * self.one[ch] + a3 * v3;
            self.one[ch] = 2.0 * v1 - self.one[ch];
            self.two[ch] = 2.0 * v2 - self.two[ch];
            out[0][ch] = v2;
            out[1][ch] = x[ch] - SQRT_2 * v1 - v2;
            out[2][ch] = x[ch] - 2.0 * SQRT_2 * v1;
        }
        out
    }
}

/// One split: its frequency on the way from one place to another.
struct Edge {
    param: usize,
    sample_rate: f64,
    freq: Glide,
    from: [f64; 3],
    to: [f64; 3],
}

impl Edge {
    fn new(param: usize, sample_rate: f64) -> Self {
        Self { param, sample_rate, freq: Glide::new(0.0, sample_rate), from: [0.0; 3], to: [0.0; 3] }
    }

    fn coefs(&self) -> [f64; 3] {
        let g = (PI * self.freq.now().exp().min(0.45 * self.sample_rate) / self.sample_rate).tan();
        let a1 = 1.0 / (1.0 + g * (g + SQRT_2));
        [a1, g * a1, g * g * a1]
    }

    fn snap(&mut self, s: &Settings) {
        self.freq.snap(s.get(self.param).ln());
        self.to = self.coefs();
        self.from = self.to;
    }

    fn tick(&mut self, s: &Settings) {
        self.freq.tick(s.get(self.param).ln());
        self.from = self.to;
        if self.freq.moves() {
            self.to = self.coefs();
        }
    }

    #[inline(always)]
    fn at(&self, i: usize) -> [f64; 3] {
        if self.from == self.to {
            return self.to;
        }
        let t = (i + 1) as f64 / GRID as f64;
        std::array::from_fn(|k| self.from[k] + (self.to[k] - self.from[k]) * t)
    }
}

pub struct Split {
    low: Edge,
    high: Edge,
    /// First and second half of each output.
    poles: [Poles; 7],
}

impl Split {
    pub fn new(sample_rate: f64) -> Self {
        Self { low: Edge::new(LOW_SPLIT, sample_rate), high: Edge::new(HIGH_SPLIT, sample_rate), poles: Default::default() }
    }

    /// From silence.
    pub fn start(&mut self, s: &Settings) {
        self.low.snap(s);
        self.high.snap(s);
        self.poles = Default::default();
    }

    pub fn tick(&mut self, s: &Settings) {
        self.low.tick(s);
        self.high.tick(s);
        self.poles.iter_mut().flat_map(|p| p.one.iter_mut().chain(&mut p.two)).for_each(flush);
    }

    /// Low, middle and high of frame `i` of the grid.
    #[inline]
    pub fn step(&mut self, x: Frame, i: usize) -> [Frame; 3] {
        let (low, high) = (self.low.at(i), self.high.at(i));
        let p = &mut self.poles;
        let [under, over, _] = p[0].step(low, x);
        let [under, ..] = p[1].step(low, under);
        let [_, over, _] = p[2].step(low, over);
        let [.., under] = p[3].step(high, under);
        let [mid, top, _] = p[4].step(high, over);
        let [mid, ..] = p[5].step(high, mid);
        let [_, top, _] = p[6].step(high, top);
        [under, mid, top]
    }
}
