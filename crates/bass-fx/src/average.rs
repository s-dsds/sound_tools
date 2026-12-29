//! Curves without fizz. A curve that bends a sound makes overtones far above what the sample rate
//! holds, and they come back down as tones that belong to no note. Taking the average of the curve
//! between two samples, instead of its value at each, weakens them before they are made: the
//! difference of the curve's integral, divided by the step.

use crate::tools::{soft, soft2, Pair};

/// Steps smaller than this would divide rounding errors by next to nothing.
const SMALL: f64 = 1e-6;

/// The average of a curve between `x1` and `x`, where its integral is `a1` and `a`.
#[inline(always)]
pub fn average(x: f64, x1: f64, a: f64, a1: f64, curve: impl Fn(f64) -> f64) -> f64 {
    let step = x - x1;
    if step.abs() < SMALL {
        curve(0.5 * (x + x1))
    } else {
        (a - a1) / step
    }
}

/// The integral of [`soft`]: 0 at 0, and even.
#[inline(always)]
pub fn soft_integral(x: f64) -> f64 {
    // x^2 / 18 + 4/3 ln(1 + x^2 / 3) up to 3, and a straight line from there.
    const AT_3: f64 = 0.5 + 4.0 / 3.0 * 1.386_294_361_119_890_6;
    let x = x.abs();
    if x < 3.0 {
        x * x * (1.0 / 18.0) + 4.0 / 3.0 * (x * x * (1.0 / 3.0)).ln_1p()
    } else {
        AT_3 + (x - 3.0)
    }
}

/// The average of `sin(k x)` between `x1` and `x`. No integral needed: it is the sine in the
/// middle, made smaller by how far the two lie apart.
#[inline(always)]
pub fn sine_average(x: f64, x1: f64, k: f64) -> f64 {
    let half = 0.5 * k * (x - x1);
    let smaller = if half.abs() < 1e-3 { 1.0 - half * half * (1.0 / 6.0) } else { half.sin() / half };
    (0.5 * k * (x + x1)).sin() * smaller
}

/// A stereo input stage bent by [`soft2`], plainly or averaged.
#[derive(Clone, Copy, Default)]
pub struct Push {
    averaged: bool,
    /// The sample before, against the ceiling, and the integral there.
    x: Pair,
    a: Pair,
}

impl Push {
    pub fn new(averaged: bool) -> Self {
        Self { averaged, ..Self::default() }
    }
    /// The same kind without a memory.
    pub fn cleared(&self) -> Self {
        Self::new(self.averaged)
    }

    /// `x` under a soft ceiling at `h`; `inv_h` is `1 / h`.
    #[inline(always)]
    pub fn take(&mut self, x: Pair, h: f64, inv_h: f64) -> Pair {
        if !self.averaged {
            return soft2(x, h, inv_h);
        }
        let u = x * inv_h;
        let a = u.map(soft_integral);
        let y = Pair(std::array::from_fn(|i| h * average(u.0[i], self.x.0[i], a.0[i], self.a.0[i], soft)));
        (self.x, self.a) = (u, a);
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_integral_grows_by_its_curve() {
        for i in -500..500 {
            let x = f64::from(i) * 0.01 + 0.003;
            let slope = (soft_integral(x + 1e-5) - soft_integral(x - 1e-5)) / 2e-5;
            assert!((slope - soft(x)).abs() < 1e-8, "{x}: {slope} {}", soft(x));
        }
        assert_eq!(soft_integral(0.0), 0.0);
    }

    #[test]
    fn a_slow_sound_comes_out_as_through_the_plain_curve() {
        let mut push = Push::new(true);
        let mut last = 0.0;
        for i in 0..5000 {
            let x = 4.0 * (f64::from(i) * 1e-3).sin();
            let y = push.take(Pair::of(x), 2.0, 0.5).0[0];
            assert!((y - 2.0 * soft(0.25 * (x + last))).abs() < 1e-5);
            last = x;
        }
    }
}
