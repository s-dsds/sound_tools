//! The filters: a two-pole state-variable filter in its trapezoidal form (after Zavalishin and Simper), which
//! stays well-behaved however fast it is moved, and the curves of the analog filters it follows.

use crate::{flush, Frame, GRID};
use std::f64::consts::{LN_2, PI};

/// The quality of a filter without a peak.
pub const FLAT: f64 = std::f64::consts::FRAC_1_SQRT_2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    LowPass,
    HighPass,
    LowShelf,
    Bell,
    HighShelf,
}

/// One filter: `freq` in Hz, `q` its quality, `gain` in dB (only for shelves and bells).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    pub kind: Kind,
    pub freq: f64,
    pub q: f64,
    pub gain: f64,
}

/// The quality of a bell that is `octaves` wide between its half-gain points.
pub fn quality(octaves: f64) -> f64 {
    0.5 / (0.5 * LN_2 * octaves).sinh()
}

/// Frequency as the bilinear transform bends it.
fn bent(freq: f64, sample_rate: f64) -> f64 {
    (PI * freq.clamp(1.0, 0.49 * sample_rate) / sample_rate).tan()
}

impl Curve {
    /// What the filter does at `freq`, in dB: the analog filter of the textbooks, seen through the bilinear
    /// transform.
    pub fn db_at(&self, freq: f64, sample_rate: f64) -> f64 {
        let w = bent(freq, sample_rate) / bent(self.freq, sample_rate);
        let (a, q) = (10f64.powf(self.gain / 40.0), self.q);
        // Each polynomial as (s², s, 1).
        let (num, den) = match self.kind {
            Kind::LowPass => ((0.0, 0.0, 1.0), (1.0, 1.0 / q, 1.0)),
            Kind::HighPass => ((1.0, 0.0, 0.0), (1.0, 1.0 / q, 1.0)),
            Kind::Bell => ((1.0, a / q, 1.0), (1.0, 1.0 / (a * q), 1.0)),
            Kind::LowShelf => ((a, a * a.sqrt() / q, a * a), (a, a.sqrt() / q, 1.0)),
            Kind::HighShelf => ((a * a, a * a.sqrt() / q, a), (1.0, a.sqrt() / q, a)),
        };
        // s = jw.
        let power = |(s2, s1, s0): (f64, f64, f64)| (s0 - s2 * w * w).powi(2) + (s1 * w).powi(2);
        10.0 * (power(num) / power(den)).max(1e-20).log10()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefs {
    a: [f64; 3],
    /// How much of the input, of the band and of the low output make the result.
    m: [f64; 3],
}

impl Coefs {
    pub fn new(c: &Curve, sample_rate: f64) -> Self {
        let g = bent(c.freq, sample_rate);
        let a = 10f64.powf(c.gain / 40.0);
        let k = 1.0 / c.q.clamp(0.05, 100.0);
        let (g, k, m) = match c.kind {
            Kind::LowPass => (g, k, [0.0, 0.0, 1.0]),
            Kind::HighPass => (g, k, [1.0, -k, -1.0]),
            Kind::Bell => (g, k / a, [1.0, k / a * (a * a - 1.0), 0.0]),
            Kind::LowShelf => (g / a.sqrt(), k, [1.0, k * (a - 1.0), a * a - 1.0]),
            Kind::HighShelf => (g * a.sqrt(), k, [a * a, k * (1.0 - a) * a, 1.0 - a * a]),
        };
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a: [a1, g * a1, g * g * a1], m }
    }

    /// The band around `freq` alone, its middle at its own level.
    pub fn band(freq: f64, q: f64, sample_rate: f64) -> Self {
        let bell = Self::new(&Curve { kind: Kind::Bell, freq, q, gain: 0.0 }, sample_rate);
        Self { m: [0.0, 1.0 / q.clamp(0.05, 100.0), 0.0], ..bell }
    }

    fn towards(&self, to: &Self, t: f64) -> Self {
        let lerp = |a: [f64; 3], b: [f64; 3]| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
        Self { a: lerp(self.a, to.a), m: lerp(self.m, to.m) }
    }
}

/// A stereo filter that may be on its way from one setting to another.
#[derive(Clone, Copy, Debug)]
pub struct Svf {
    from: Coefs,
    to: Coefs,
    one: Frame,
    two: Frame,
}

impl Svf {
    pub fn new(curve: &Curve, sample_rate: f64) -> Self {
        let c = Coefs::new(curve, sample_rate);
        Self { from: c, to: c, one: [0.0; 2], two: [0.0; 2] }
    }

    /// The next grid begins, and by its end the filter is there.
    pub fn go(&mut self, to: Coefs) {
        self.from = self.to;
        self.to = to;
    }

    /// The next grid begins, and nothing changes.
    pub fn stay(&mut self) {
        self.from = self.to;
    }

    pub fn snap(&mut self, to: Coefs) {
        (self.from, self.to) = (to, to);
    }

    pub fn clear(&mut self) {
        (self.one, self.two) = ([0.0; 2], [0.0; 2]);
    }

    /// Once in a grid.
    pub fn flush(&mut self) {
        self.one.iter_mut().chain(&mut self.two).for_each(flush);
    }

    #[inline]
    pub fn at(&self, i: usize) -> Coefs {
        if self.from == self.to {
            self.to
        } else {
            self.from.towards(&self.to, (i + 1) as f64 / GRID as f64)
        }
    }

    #[inline(always)]
    pub fn step(&mut self, c: &Coefs, x: Frame) -> Frame {
        let ([a1, a2, a3], [m0, m1, m2]) = (c.a, c.m);
        std::array::from_fn(|ch| {
            let v3 = x[ch] - self.two[ch];
            let v1 = a1 * self.one[ch] + a2 * v3;
            let v2 = self.two[ch] + a2 * self.one[ch] + a3 * v3;
            self.one[ch] = 2.0 * v1 - self.one[ch];
            self.two[ch] = 2.0 * v2 - self.two[ch];
            m0 * x[ch] + m1 * v1 + m2 * v2
        })
    }

    /// Filters frames `at..` of the grid.
    pub fn run(&mut self, x: &mut [Frame], at: usize) {
        if self.from == self.to {
            let c = self.to;
            x.iter_mut().for_each(|x| *x = self.step(&c, *x));
        } else {
            for (i, x) in x.iter_mut().enumerate() {
                let c = self.at(at + i);
                *x = self.step(&c, *x);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const SR: f64 = 48_000.0;

    /// Level of a sine that went through, by correlation over whole periods.
    fn measured(curve: &Curve, freq: f64) -> f64 {
        let mut f = Svf::new(curve, SR);
        let (settle, periods) = (24_000, (freq * 0.5).ceil());
        let n = (periods * SR / freq).round() as usize;
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..settle + n {
            let t = TAU * freq * i as f64 / SR;
            let c = f.to;
            let y = f.step(&c, [t.sin(), 0.0])[0];
            if i >= settle {
                re += y * t.sin();
                im += y * t.cos();
            }
        }
        20.0 * (2.0 * re.hypot(im) / n as f64).log10()
    }

    #[test]
    fn every_filter_does_what_its_analog_model_does() {
        for kind in [Kind::LowPass, Kind::HighPass, Kind::LowShelf, Kind::Bell, Kind::HighShelf] {
            for (freq, q, gain) in [(90.0, 0.7, 6.0), (1000.0, 2.0, -12.0), (9000.0, 0.5, 18.0), (3000.0, 4.0, 9.0)] {
                let curve = Curve { kind, freq, q, gain };
                for at in [40.0, 200.0, 950.0, 2900.0, 9000.0, 17_000.0] {
                    let want = curve.db_at(at, SR);
                    if want > -70.0 {
                        let got = measured(&curve, at);
                        assert!((got - want).abs() < 0.05, "{curve:?} at {at}: {got:.2}, not {want:.2}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_curves_have_the_heights_and_slopes_they_are_named_for() {
        let db = |kind, q, gain, at| Curve { kind, freq: 1000.0, q, gain }.db_at(at, 192_000.0);
        assert!((db(Kind::Bell, 1.0, 9.0, 1000.0) - 9.0).abs() < 1e-9);
        assert!((db(Kind::LowShelf, FLAT, 6.0, 20.0) - 6.0).abs() < 0.01 && db(Kind::LowShelf, FLAT, 6.0, 30_000.0).abs() < 0.01);
        assert!((db(Kind::LowShelf, FLAT, 6.0, 1000.0) - 3.0).abs() < 0.01, "half way at its frequency");
        assert!((db(Kind::HighShelf, FLAT, 6.0, 30_000.0) - 6.0).abs() < 0.01 && db(Kind::HighShelf, FLAT, 6.0, 20.0).abs() < 0.01);
        assert!((db(Kind::LowPass, FLAT, 0.0, 1000.0) + 3.01).abs() < 0.01);
        assert!((db(Kind::HighPass, FLAT, 0.0, 125.0) - db(Kind::HighPass, FLAT, 0.0, 62.5) - 12.0).abs() < 0.1);
        // A bell of one octave: half its gain at half an octave to each side.
        let q = quality(1.0);
        assert!((db(Kind::Bell, q, 12.0, 1000.0 * 2f64.sqrt()) - 6.0).abs() < 0.1, "{}", db(Kind::Bell, q, 12.0, 1414.2));
    }

    #[test]
    fn a_filter_that_jumps_about_stays_calm() {
        let mut seed = 1u64;
        let mut rand = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        for kind in [Kind::LowPass, Kind::HighPass, Kind::LowShelf, Kind::Bell, Kind::HighShelf] {
            let mut f = Svf::new(&Curve { kind, freq: 1000.0, q: 1.0, gain: 0.0 }, SR);
            let mut peak = 0.0f64;
            for _ in 0..4000 {
                let c = Curve { kind, freq: 20.0 * 1000f64.powf(rand()), q: 0.3 + 5.0 * rand(), gain: 24.0 * rand() - 12.0 };
                f.go(Coefs::new(&c, SR));
                let mut x: [Frame; GRID] = std::array::from_fn(|_| [2.0 * rand() - 1.0; 2]);
                f.run(&mut x, 0);
                peak = x.iter().flatten().fold(peak, |m, v| m.max(v.abs()));
            }
            assert!(peak < 60.0, "{kind:?}: {peak}");
        }
    }
}
