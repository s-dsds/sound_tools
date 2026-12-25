//! A stereo delay line with smooth fractional reads.

use crate::tools::{out, Pair};

pub(crate) struct Line {
    buf: Vec<[f32; 2]>,
    at: usize,
    /// Values written since the last clear; older ones read as silence, so clearing costs nothing.
    filled: usize,
}

impl Line {
    /// Can be read up to `longest` samples back. The only place that allocates.
    pub fn new(longest: usize) -> Self {
        Self { buf: vec![[0.0; 2]; (longest + 4).next_power_of_two()], at: 0, filled: 0 }
    }

    pub fn clear(&mut self) {
        self.filled = 0;
    }

    #[inline(always)]
    pub fn push(&mut self, x: Pair) {
        self.at = (self.at + 1) & (self.buf.len() - 1);
        self.buf[self.at] = [out(x.0[0]), out(x.0[1])];
        self.filled = (self.filled + 1).min(self.buf.len());
    }

    /// What was pushed `d` pushes ago; 1 is the newest.
    #[inline(always)]
    pub fn tap(&self, d: usize) -> Pair {
        if d == 0 || d > self.filled {
            return Pair::ZERO;
        }
        let [l, r] = self.buf[self.at.wrapping_sub(d - 1) & (self.buf.len() - 1)];
        Pair::new(l, r)
    }

    /// Reads between samples, `d` at least 2: four points of Lagrange, flatter at the top than a
    /// spline and exact on whole delays.
    #[inline(always)]
    pub fn read(&self, d: f64) -> Pair {
        let ([y0, y1, y2, y3], w) = self.four(d);
        let sum = |c: usize| y0[c] * w[0] + y1[c] * w[1] + y2[c] * w[2] + y3[c] * w[3];
        Pair::new(sum(0), sum(1))
    }

    /// One side of [`Line::read`].
    #[inline(always)]
    pub fn read_side(&self, d: f64, side: usize) -> f64 {
        let ([y0, y1, y2, y3], w) = self.four(d);
        f64::from(y0[side] * w[0] + y1[side] * w[1] + y2[side] * w[2] + y3[side] * w[3])
    }

    /// Each side at its own delay.
    #[inline(always)]
    pub fn read_apart(&self, l: f64, r: f64) -> Pair {
        Pair([self.read_side(l, 0), self.read_side(r, 1)])
    }

    /// The four frames around a delay, and their weights.
    #[inline(always)]
    fn four(&self, d: f64) -> ([[f32; 2]; 4], [f32; 4]) {
        let d = if d > 2.0 { d.min((self.buf.len() - 3) as f64) } else { 2.0 };
        // Through i32: a plain conversion where one to usize would check its range.
        let i = d as i32;
        let f = (d - f64::from(i)) as f32;
        let i = i as usize;
        let mask = self.buf.len() - 1;
        let mut y = [[0.0; 2]; 4];
        for (k, y) in y.iter_mut().enumerate() {
            if i + k <= self.filled + 1 {
                *y = self.buf[(self.at + 2).wrapping_sub(i + k) & mask];
            }
        }
        let (a, b, c) = (f + 1.0, f - 1.0, f - 2.0);
        const SIXTH: f32 = 1.0 / 6.0;
        (y, [-f * b * c * SIXTH, a * b * c * 0.5, -a * f * c * 0.5, a * f * b * SIXTH])
    }
}
