//! Doubling and halving the sample rate with polyphase half-band filters made of allpasses:
//! steep, a handful of samples of delay, and hardly any work. They turn phases near the top of
//! the band, like an analog filter does.

use crate::tools::{out, Pair};
use std::f64::consts::PI;

/// Coefficients of a half-band filter with `N` allpasses and the given width of the transition
/// (a share of the higher sample rate, centred on a quarter of it). Elliptic design after
/// Valenzuela and Constantinides, by theta series.
pub(crate) fn design<const N: usize>(transition: f64) -> [f64; N] {
    let k = ((1.0 - 2.0 * transition) * PI / 4.0).tan().powi(2);
    let root = (1.0 - k * k).powf(0.25);
    let e = 0.5 * (1.0 - root) / (1.0 + root);
    let e4 = e.powi(4);
    let q = e * (1.0 + e4 * (2.0 + e4 * (15.0 + 150.0 * e4)));
    let order = (2 * N + 1) as f64;
    std::array::from_fn(|index| {
        let c = (index + 1) as f64;
        let (mut num, mut den) = (0.0, 0.5);
        for i in 0..24 {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            let n = i as f64;
            num += sign * q.powf(n * (n + 1.0)) * ((2.0 * n + 1.0) * c * PI / order).sin();
            if i > 0 {
                den += sign * q.powf(n * n) * (2.0 * n * c * PI / order).cos();
            }
        }
        let ww = (num * q.powf(0.25) / den).powi(2);
        let x = ((1.0 - ww * k) * (1.0 - ww / k)).sqrt() / (1.0 + ww);
        (1.0 - x) / (1.0 + x)
    })
}

/// The two allpass chains of a half-band filter.
#[derive(Clone)]
pub(crate) struct Half<const N: usize> {
    c: [f64; N],
    /// What went into and came out of each allpass last time.
    x: [Pair; N],
    y: [Pair; N],
}

impl<const N: usize> Half<N> {
    pub fn new(transition: f64) -> Self {
        Self { c: design(transition), x: [Pair::ZERO; N], y: [Pair::ZERO; N] }
    }

    pub fn reset(&mut self) {
        self.x = [Pair::ZERO; N];
        self.y = [Pair::ZERO; N];
    }

    pub fn flush(&mut self) {
        self.x.iter_mut().chain(&mut self.y).for_each(Pair::flush);
    }

    /// Even allpasses act on `a`, odd ones on `b`.
    #[inline(always)]
    fn tick(&mut self, a: Pair, b: Pair) -> (Pair, Pair) {
        let mut v = [a, b];
        for i in 0..N {
            let input = v[i % 2];
            let y = (input - self.y[i]) * self.c[i] + self.x[i];
            self.x[i] = input;
            self.y[i] = y;
            v[i % 2] = y;
        }
        (v[0], v[1])
    }

    /// One sample in, two out.
    #[inline(always)]
    pub fn up(&mut self, x: Pair) -> [Pair; 2] {
        let (a, b) = self.tick(x, x);
        [a, b]
    }

    /// Two samples in, one out.
    #[inline(always)]
    pub fn down(&mut self, x: [Pair; 2]) -> Pair {
        let (a, b) = self.tick(x[1], x[0]);
        (a + b) * 0.5
    }
}

/// Allpasses of the public pair, and their transition: flat up to 0.46 of the lower rate, over
/// 90 dB down from 0.54.
pub(crate) const STEEP: usize = 8;
pub(crate) const STEEP_WIDTH: f64 = 0.04;

/// To twice the rate, stereo.
pub struct Up2 {
    half: Half<STEEP>,
}

impl Default for Up2 {
    fn default() -> Self {
        Self::new()
    }
}

impl Up2 {
    pub fn new() -> Self {
        Self { half: Half::new(STEEP_WIDTH) }
    }

    /// `out` is twice as long as `input`.
    pub fn process(&mut self, input: [&[f32]; 2], out: [&mut [f32]; 2]) {
        let [il, ir] = input;
        let [ol, or] = out;
        for ((l, r), (ol, or)) in il.iter().zip(ir).zip(ol.chunks_exact_mut(2).zip(or.chunks_exact_mut(2))) {
            let [a, b] = self.half.up(Pair::new(crate::tools::guard(*l), crate::tools::guard(*r)));
            (ol[0], or[0]) = (self::out(a.0[0]), self::out(a.0[1]));
            (ol[1], or[1]) = (self::out(b.0[0]), self::out(b.0[1]));
        }
        self.half.flush();
    }

    pub fn reset(&mut self) {
        self.half.reset();
    }
}

/// To half the rate, stereo.
pub struct Down2 {
    half: Half<STEEP>,
}

impl Default for Down2 {
    fn default() -> Self {
        Self::new()
    }
}

impl Down2 {
    pub fn new() -> Self {
        Self { half: Half::new(STEEP_WIDTH) }
    }

    /// `input` is twice as long as `out`.
    pub fn process(&mut self, input: [&[f32]; 2], out: [&mut [f32]; 2]) {
        let [il, ir] = input;
        let [ol, or] = out;
        let guard = crate::tools::guard;
        for ((l, r), (ol, or)) in il.chunks_exact(2).zip(ir.chunks_exact(2)).zip(ol.iter_mut().zip(or.iter_mut())) {
            let y = self.half.down([Pair::new(guard(l[0]), guard(r[0])), Pair::new(guard(l[1]), guard(r[1]))]);
            (*ol, *or) = (self::out(y.0[0]), self::out(y.0[1]));
        }
        self.half.flush();
    }

    pub fn reset(&mut self) {
        self.half.reset();
    }
}
