//! Filters of second order, two channels at once, each with its own tuning.

use bass_fx::parts::{warp, Pair};

const ONE: Pair = Pair([1.0; 2]);

/// How a [`Section`] is tuned, and how input, band and low add up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Coefs {
    g: Pair,
    k: Pair,
    /// 1 / (1 + g (g + k)), worked out once: a division for every sample would cost more than all
    /// the rest.
    a: Pair,
    mix: [Pair; 3],
}

impl Coefs {
    /// Changes nothing.
    pub const FLAT: Self = Self { g: Pair::ZERO, k: ONE, a: ONE, mix: [ONE, Pair::ZERO, Pair::ZERO] };

    fn new(g: Pair, k: Pair, mix: [Pair; 3]) -> Self {
        Self { g, k, a: Pair::of(1.0) / (g * (g + k) + 1.0), mix }
    }

    pub fn high(hz: f64, q: f64, sr: f64) -> Self {
        let k = Pair::of(1.0 / q);
        Self::new(Pair::of(warp(hz, sr)), k, [Pair::of(1.0), -k, Pair::of(-1.0)])
    }

    pub fn low(hz: [f64; 2], q: f64, sr: f64) -> Self {
        Self::new(Pair(hz.map(|hz| warp(hz, sr))), Pair::of(1.0 / q), [Pair::ZERO, Pair::ZERO, Pair::of(1.0)])
    }

    /// Leaves all loudness alone and turns phases as a crossover of twice this order does.
    pub fn turn(hz: f64, q: f64, sr: f64) -> Self {
        let k = Pair::of(1.0 / q);
        Self::new(Pair::of(warp(hz, sr)), k, [Pair::of(1.0), k * -2.0, Pair::ZERO])
    }

    pub fn bell(hz: [f64; 2], q: f64, db: [f64; 2], sr: f64) -> Self {
        let gain = Pair(db.map(|v| 10f64.powf(v / 40.0)));
        let k = Pair::of(1.0) / (gain * q);
        Self::new(Pair(hz.map(|hz| warp(hz, sr))), k, [Pair::of(1.0), k * (gain * gain - Pair::of(1.0)), Pair::ZERO])
    }

    pub fn high_shelf(hz: f64, db: [f64; 2], sr: f64) -> Self {
        let gain = Pair(db.map(|v| 10f64.powf(v / 40.0)));
        let k = Pair::of(std::f64::consts::SQRT_2);
        let one = Pair::of(1.0);
        Self::new(gain.map(f64::sqrt) * warp(hz, sr), k, [gain * gain, k * (one - gain) * gain, one - gain * gain])
    }

    pub fn low_shelf(hz: f64, db: f64, sr: f64) -> Self {
        let gain = 10f64.powf(db / 40.0);
        let k = Pair::of(std::f64::consts::SQRT_2);
        Self::new(Pair::of(warp(hz, sr) / gain.sqrt()), k, [Pair::of(1.0), k * (gain - 1.0), Pair::of(gain * gain - 1.0)])
    }

    /// Gain of one side, as real and imaginary part, at the frequency whose [`warp`] is `at`:
    /// trapezoidal integrators see it through a tangent.
    pub fn at(&self, at: f64, side: usize) -> [f64; 2] {
        let w = at / self.g.0[side];
        let k = self.k.0[side];
        let [m0, m1, m2] = self.mix.map(|m| m.0[side]);
        // (m0 (s2 + k s + 1) + m1 s + m2) / (s2 + k s + 1) at s = iw.
        let (dr, di) = (1.0 - w * w, k * w);
        let (nr, ni) = (m0 * dr + m2, m0 * di + m1 * w);
        let size = dr * dr + di * di;
        [(nr * dr + ni * di) / size, (ni * dr - nr * di) / size]
    }

    /// `share` of the way to `to`.
    pub fn toward(&self, to: &Self, share: f64) -> Self {
        let mix = |a: Pair, b: Pair| a + (b - a) * share;
        Self::new(mix(self.g, to.g), mix(self.k, to.k), std::array::from_fn(|i| mix(self.mix[i], to.mix[i])))
    }
}

/// A trapezoidal state-variable filter: stays calm however its tuning moves.
#[derive(Clone, Copy, Default)]
pub(crate) struct Section {
    s: [Pair; 2],
}

/// Runs a row of sections over some frames, a few at a time: the processor can then work on several frames at
/// once, which takes half as long as all sections for one frame after the other.
#[inline(always)]
pub(crate) fn in_row(sections: &mut [Section], c: &[Coefs], frames: &mut [Pair]) {
    const GROUP: usize = 3;
    for (s, c) in sections.chunks_mut(GROUP).zip(c.chunks(GROUP)) {
        for y in frames.iter_mut() {
            *y = s.iter_mut().zip(c).fold(*y, |v, (s, c)| s.tick(c, v));
        }
    }
}

impl Section {
    #[inline(always)]
    pub fn tick(&mut self, c: &Coefs, x: Pair) -> Pair {
        let band = (self.s[0] + (x - self.s[1]) * c.g) * c.a;
        let low = self.s[1] + band * c.g;
        self.s[0] = band * 2.0 - self.s[0];
        self.s[1] = low * 2.0 - self.s[1];
        x * c.mix[0] + band * c.mix[1] + low * c.mix[2]
    }

    pub fn flush(&mut self) {
        self.s.iter_mut().for_each(Pair::flush);
    }
}
