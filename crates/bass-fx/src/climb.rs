//! Up to a multiple of the sample rate and down again, for the clean quality.
//!
//! At 48 kHz everything up to 20.8 kHz stays and from 22.5 kHz on nothing is left (-100 dB). What
//! lies between there and 24 kHz would do no harm by itself, but its mirror images come so close
//! to it that no way up could keep them out, and the next curve would mix them all into the sound.

use crate::half::{design, Half};
use crate::tools::Pair;

/// The most a [`Climb`] multiplies the rate by.
pub const HIGHEST: usize = 8;

/// Allpasses of the last way down, the width of its edge, and where that lies (at the doubled
/// rate, whose half is 0.5).
const EDGE: usize = 10;
const EDGE_WIDTH: f64 = 0.026;
const EDGE_AT: f64 = 0.2215;

/// A half-band filter moved down a little: every delay in it became an allpass.
#[derive(Clone)]
struct Edge {
    a: f64,
    /// Coefficients and the last two samples in and out, per allpass.
    c: [[f64; 2]; EDGE],
    s: [[Pair; 4]; EDGE],
    /// The lone delay of the second chain: the last sample in and out.
    lone: [Pair; 2],
}

impl Edge {
    fn new() -> Self {
        use std::f64::consts::{FRAC_PI_2, TAU};
        let w = TAU * EDGE_AT;
        let a = (0.5 * (FRAC_PI_2 - w)).sin() / (0.5 * (FRAC_PI_2 + w)).sin();
        let c = design::<EDGE>(EDGE_WIDTH).map(|c| {
            let whole = 1.0 + c * a * a;
            [-2.0 * a * (1.0 + c) / whole, (a * a + c) / whole]
        });
        Self { a, c, s: [[Pair::ZERO; 4]; EDGE], lone: [Pair::ZERO; 2] }
    }

    fn reset(&mut self) {
        self.s = [[Pair::ZERO; 4]; EDGE];
        self.lone = [Pair::ZERO; 2];
    }

    fn flush(&mut self) {
        self.s.iter_mut().flatten().chain(&mut self.lone).for_each(Pair::flush);
    }

    #[inline(always)]
    fn tick(&mut self, x: Pair) -> Pair {
        let lone = self.lone[0] + (self.lone[1] - x) * self.a;
        self.lone = [x, lone];
        let mut v = [x, lone];
        for (i, (c, s)) in self.c.iter().zip(&mut self.s).enumerate() {
            let x = v[i % 2];
            let [x1, x2, y1, y2] = *s;
            let y = (x - y2) * c[1] + (x1 - y1) * c[0] + x2;
            *s = [x, x1, y, y1];
            v[i % 2] = y;
        }
        (v[0] + v[1]) * 0.5
    }

    #[inline(always)]
    fn down(&mut self, x: [Pair; 2]) -> Pair {
        self.tick(x[0]);
        self.tick(x[1])
    }
}

/// The way in one direction; each has a first step of its own.
#[derive(Clone)]
struct Way {
    steep: Half<10>,
    edge: Edge,
    middle: Half<5>,
    top: Half<3>,
}

impl Way {
    fn new() -> Self {
        Self { steep: Half::new(0.029), edge: Edge::new(), middle: Half::new(0.25), top: Half::new(0.37) }
    }
    fn reset(&mut self) {
        self.steep.reset();
        self.edge.reset();
        self.middle.reset();
        self.top.reset();
    }
    fn flush(&mut self) {
        self.steep.flush();
        self.edge.flush();
        self.middle.flush();
        self.top.flush();
    }
}

/// Between the host's rate and 2, 4 or 8 times that.
#[derive(Clone)]
pub struct Climb {
    factor: usize,
    up: Way,
    down: Way,
}

impl Climb {
    /// `factor` counts as the nearest of 2, 4 and 8 below it.
    pub fn new(factor: usize) -> Self {
        let factor = match factor {
            0..=3 => 2,
            4..=7 => 4,
            _ => 8,
        };
        Self { factor, up: Way::new(), down: Way::new() }
    }

    /// `at_48` at the usual rates, less from 88.2 kHz on, where there is more room to begin with.
    pub fn for_rate(sample_rate: f64, at_48: usize) -> Self {
        Self::new(if sample_rate < 80_000.0 { at_48 } else if sample_rate < 160_000.0 { at_48 / 2 } else { at_48 / 4 })
    }

    pub fn factor(&self) -> usize {
        self.factor
    }

    /// One frame becomes as many as the factor says.
    #[inline(always)]
    pub fn up(&mut self, x: Pair, out: &mut [Pair]) {
        let two = self.up.steep.up(x);
        if self.factor == 2 {
            out.copy_from_slice(&two);
            return;
        }
        for (x, out) in two.into_iter().zip(out.chunks_exact_mut(self.factor / 2)) {
            let two = self.up.middle.up(x);
            if self.factor == 4 {
                out.copy_from_slice(&two);
                continue;
            }
            for (x, out) in two.into_iter().zip(out.chunks_exact_mut(2)) {
                out.copy_from_slice(&self.up.top.up(x));
            }
        }
    }

    /// And back.
    #[inline(always)]
    pub fn down(&mut self, x: &[Pair]) -> Pair {
        let mut four = [Pair::ZERO; 4];
        let x = if self.factor == 8 {
            for (y, x) in four.iter_mut().zip(x.chunks_exact(2)) {
                *y = self.down.top.down([x[0], x[1]]);
            }
            &four[..]
        } else {
            x
        };
        let two = if self.factor == 2 {
            [x[0], x[1]]
        } else {
            [self.down.middle.down([x[0], x[1]]), self.down.middle.down([x[2], x[3]])]
        };
        self.down.edge.down(two)
    }

    pub fn flush(&mut self) {
        self.up.flush();
        self.down.flush();
    }

    pub fn reset(&mut self) {
        self.up.reset();
        self.down.reset();
    }
}

/// The way down alone, for a sound that is made at the higher rate.
#[derive(Clone)]
pub struct Down(Climb);

impl Down {
    pub fn new(factor: usize) -> Self {
        Self(Climb::new(factor))
    }

    pub fn factor(&self) -> usize {
        self.0.factor
    }

    /// `input` is as many times longer than `out` as the factor says.
    pub fn process(&mut self, input: [&[f32]; 2], out: [&mut [f32]; 2]) {
        use crate::tools::{guard, out as leave};
        let factor = self.0.factor;
        let [il, ir] = input;
        let [ol, or] = out;
        let mut steps = [Pair::ZERO; HIGHEST];
        for ((l, r), (ol, or)) in il.chunks_exact(factor).zip(ir.chunks_exact(factor)).zip(ol.iter_mut().zip(or.iter_mut())) {
            for ((s, l), r) in steps.iter_mut().zip(l).zip(r) {
                *s = Pair::new(guard(*l), guard(*r));
            }
            let y = self.0.down(&steps[..factor]);
            (*ol, *or) = (leave(y.0[0]), leave(y.0[1]));
        }
        self.0.down.flush();
    }

    pub fn reset(&mut self) {
        self.0.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Loudness of a sine after a way, in dB; `hz` is at the high rate of 48 kHz times `factor`.
    fn through(factor: usize, hz: f64) -> f64 {
        let mut down = Climb::new(factor);
        let rate = 48_000.0 * factor as f64;
        let mut sum = 0.0;
        for i in 0..6000 {
            let steps: Vec<Pair> = (0..factor).map(|k| Pair::of((TAU * hz * (i * factor + k) as f64 / rate).sin())).collect();
            let y = down.down(&steps).0[0];
            // Whole cycles of everything asked for below.
            if i >= 1200 {
                sum += y * y;
            }
        }
        10.0 * (2.0 * sum / 4800.0).max(1e-20).log10()
    }

    #[test]
    fn what_can_be_heard_stays_and_the_rest_goes() {
        for factor in [2, 4, 8] {
            for hz in [100.0, 10_000.0, 20_700.0] {
                assert!(through(factor, hz).abs() < 0.01, "{factor}, {hz}: {}", through(factor, hz));
            }
            for hz in [22_500.0, 25_000.0, 30_000.0, 47_000.0] {
                assert!(through(factor, hz) < -99.0, "{factor}, {hz}: {}", through(factor, hz));
            }
        }
        for hz in [70_000.0, 100_000.0, 180_000.0] {
            assert!(through(8, hz) < -99.0, "{hz}: {}", through(8, hz));
        }
    }
}
