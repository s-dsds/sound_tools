//! Small shared pieces: a stereo pair of numbers, saturation, glides and guards.

use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub};

/// Left and right. Two f64 fill one SSE register, so stereo costs what mono does, and filters
/// tuned to 20 Hz at 192 kHz keep their precision.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pair(pub [f64; 2]);

impl Pair {
    pub const ZERO: Self = Self([0.0; 2]);
    #[inline(always)]
    pub fn of(v: f64) -> Self {
        Self([v; 2])
    }
    #[inline(always)]
    pub fn new(l: f32, r: f32) -> Self {
        Self([f64::from(l), f64::from(r)])
    }
    #[inline(always)]
    pub fn map(self, f: impl Fn(f64) -> f64) -> Self {
        Self([f(self.0[0]), f(self.0[1])])
    }
    #[inline(always)]
    pub fn limit(self, bound: f64) -> Self {
        self.map(|v| limit(v, bound))
    }
    #[inline(always)]
    pub fn swapped(self) -> Self {
        Self([self.0[1], self.0[0]])
    }
    /// State that has died away (or, against all care, broken) becomes 0. Far too small to be
    /// heard or even to survive the way out to f32, so where blocks end does not matter.
    #[inline]
    pub fn flush(&mut self) {
        for v in &mut self.0 {
            if !(v.abs() > 1e-60 && v.is_finite()) {
                *v = 0.0;
            }
        }
    }
}

macro_rules! op {
    ($($trait:ident $name:ident $op:tt),+) => {$(
        impl $trait for Pair {
            type Output = Self;
            #[inline(always)]
            fn $name(self, o: Self) -> Self {
                Self([self.0[0] $op o.0[0], self.0[1] $op o.0[1]])
            }
        }
        impl $trait<f64> for Pair {
            type Output = Self;
            #[inline(always)]
            fn $name(self, o: f64) -> Self {
                Self([self.0[0] $op o, self.0[1] $op o])
            }
        }
    )+};
}
op!(Add add +, Sub sub -, Mul mul *, Div div /);
impl Neg for Pair {
    type Output = Self;
    #[inline(always)]
    fn neg(self) -> Self {
        Self([-self.0[0], -self.0[1]])
    }
}
impl AddAssign for Pair {
    #[inline(always)]
    fn add_assign(&mut self, o: Self) {
        *self = *self + o;
    }
}

/// `x` within ±`bound`. Written so that it compiles to two plain instructions, which `f64::min`
/// with its rules for NaN does not.
#[inline(always)]
pub(crate) fn limit(x: f64, bound: f64) -> f64 {
    let x = if x < bound { x } else { bound };
    if x > -bound {
        x
    } else {
        -bound
    }
}

/// Rounds down, for values that fit an i32: plain instructions, where `f64::floor` is a call on
/// older processors.
#[inline(always)]
pub(crate) fn floor(x: f64) -> f64 {
    let whole = f64::from(limit(x, 2e9) as i32);
    whole - if whole > x { 1.0 } else { 0.0 }
}

/// A rational stand-in for tanh: slope 1 at 0, exactly ±1 from ±3 on.
#[inline(always)]
pub(crate) fn soft(x: f64) -> f64 {
    let x = limit(x, 3.0);
    let q = x * x;
    x * (27.0 + q) / (27.0 + 9.0 * q)
}

/// [`soft`] with its ceiling at `h`.
#[inline(always)]
pub(crate) fn soft2(x: Pair, h: f64, inv_h: f64) -> Pair {
    let x = (x * inv_h).limit(3.0);
    let q = x * x;
    x * (q + 27.0) * h / (q * 9.0 + 27.0)
}

/// A cubic saturation with its ceiling at `h`, reached at 1.5 `h`: no division, for the inside of
/// feedback loops, where every step waits for the one before.
#[inline(always)]
pub(crate) fn round(x: Pair, h: f64) -> Pair {
    let c = 4.0 / 27.0 / (h * h);
    let x = x.limit(1.5 * h);
    x - x * (x * x * c)
}

/// `v` inside `lo..=hi`; NaN counts as the lowest.
#[inline]
pub(crate) fn clamp(v: f32, lo: f32, hi: f32) -> f64 {
    f64::from(if v.is_nan() { lo } else { v.clamp(lo, hi) })
}

#[inline]
pub(crate) fn unit(v: f32) -> f64 {
    clamp(v, 0.0, 1.0)
}

/// Decibels to gain; exactly 1 at 0 dB.
#[inline]
pub(crate) fn db(v: f64) -> f64 {
    if v == 0.0 {
        1.0
    } else {
        10f64.powf(v / 20.0)
    }
}

/// Nothing louder than this gets in, and NaN not at all: with sane input and settings, no unit
/// can reach a broken state.
const MAX_INPUT: f32 = 64.0;

#[inline(always)]
pub(crate) fn guard(x: f32) -> f32 {
    if x.abs() <= MAX_INPUT {
        x
    } else if x.is_nan() {
        0.0
    } else {
        MAX_INPUT.copysign(x)
    }
}

/// On the way out: what would be a denormal in f32 (slow for everyone downstream) becomes 0.
#[inline(always)]
pub(crate) fn out(x: f64) -> f32 {
    if x.abs() < 1e-30 {
        0.0
    } else {
        x as f32
    }
}

/// A straight glide over a block; stays exactly put when there is nowhere to go.
#[derive(Clone, Copy)]
pub(crate) struct Lin {
    v: f64,
    step: f64,
}

impl Lin {
    pub const STILL: Self = Self { v: 0.0, step: 0.0 };
    #[inline]
    pub fn new(from: f64, to: f64, frames: usize) -> Self {
        Self { v: from, step: (to - from) / frames.max(1) as f64 }
    }
    #[inline(always)]
    pub fn next(&mut self) -> f64 {
        self.v += self.step;
        self.v
    }
}

/// A glide by equal ratios, for frequencies and times. Both ends must be above 0.
#[derive(Clone, Copy)]
pub(crate) struct Geo {
    v: f64,
    ratio: f64,
}

impl Geo {
    pub const STILL: Self = Self { v: 1.0, ratio: 1.0 };
    #[inline]
    pub fn new(from: f64, to: f64, frames: usize) -> Self {
        let ratio = if from == to { 1.0 } else { (to / from).powf(1.0 / frames.max(1) as f64) };
        Self { v: from, ratio }
    }
    #[inline(always)]
    pub fn next(&mut self) -> f64 {
        self.v *= self.ratio;
        self.v
    }
}

/// `tan(pi f / sr)`, the coefficient of a trapezoidal integrator tuned to `f`.
#[inline]
pub(crate) fn warp(hz: f64, sr: f64) -> f64 {
    (std::f64::consts::PI * hz.clamp(1.0, 0.49 * sr) / sr).tan()
}

/// Level under which a tail counts as gone (-100 dB).
pub(crate) const SILENT: f64 = 1e-5;

/// Notices when a unit has been silent, in and out, for longer than anything it holds can hide.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tail {
    quiet: usize,
}

impl Tail {
    pub fn new() -> Self {
        Self { quiet: usize::MAX / 2 }
    }
    /// One that has yet to hear silence.
    pub fn busy() -> Self {
        Self { quiet: 0 }
    }
    /// Takes the loudest value anywhere in the unit during `frames`.
    #[inline]
    pub fn feed(&mut self, peak: f64, frames: usize) {
        self.quiet = if peak < SILENT { self.quiet.saturating_add(frames) } else { 0 };
    }
    #[inline]
    pub fn over(&self, hold: usize) -> bool {
        self.quiet > hold
    }
}

/// Loudest sample of both sides.
#[inline]
pub(crate) fn peak_of(l: &[f32], r: &[f32]) -> f64 {
    f64::from(l.iter().chain(r).fold(0.0f32, |m, v| m.max(v.abs())))
}

/// Splits both sides into the pieces a glide is spread over and hands them on.
#[inline]
pub(crate) fn pieces(l: &mut [f32], r: &mut [f32], mut f: impl FnMut(&mut [f32], &mut [f32])) {
    for (l, r) in l.chunks_mut(crate::MAX_BLOCK).zip(r.chunks_mut(crate::MAX_BLOCK)) {
        let n = l.len().min(r.len());
        f(&mut l[..n], &mut r[..n]);
    }
}

/// Loudness of the dry sound, for units whose tail steps back while something plays: quick to
/// notice, slow to forget.
#[derive(Clone, Copy)]
pub(crate) struct Ducker {
    level: f64,
    rise: f64,
    fall: f64,
}

impl Ducker {
    pub fn new(sr: f64) -> Self {
        let rate = |seconds: f64| 1.0 - (-1.0 / (seconds * sr)).exp();
        Self { level: 0.0, rise: rate(0.004), fall: rate(0.16) }
    }

    pub fn reset(&mut self) {
        self.level = 0.0;
    }

    /// Gain of the tail, for the dry sample `x`: at an amount of 1 a loud bass silences it.
    #[inline(always)]
    pub fn tick(&mut self, x: Pair, amount: f64) -> f64 {
        let v = x.0[0].abs().max(x.0[1].abs());
        self.level += (v - self.level) * if v > self.level { self.rise } else { self.fall };
        1.0 - amount * soft(self.level * 5.0)
    }

    pub fn flush(&mut self) {
        if self.level < 1e-30 {
            self.level = 0.0;
        }
    }
}
