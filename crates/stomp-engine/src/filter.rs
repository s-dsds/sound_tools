//! The equalisers between the stages: one two-pole filter in its state-variable form, in double
//! precision, since what follows it is driven by up to 48 dB and runs at eight times the rate.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    LowCut { q: f64 },
    HighCut { q: f64 },
    Bell { q: f64, db: f64 },
    HighShelf { db: f64 },
}

/// What a [`Filter`] needs to know.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Coefs {
    a1: f64,
    a2: f64,
    a3: f64,
    /// How much of the input, the band and the low make the output.
    mix: [f64; 3],
}

impl Coefs {
    pub fn new(kind: Kind, hz: f64, rate: f64) -> Self {
        let mut g = (PI * hz.clamp(1.0, 0.45 * rate) / rate).tan();
        let size = |db: f64| 10f64.powf(db / 40.0);
        let (k, mix) = match kind {
            Kind::LowCut { q } => (1.0 / q, [1.0, -1.0 / q, -1.0]),
            Kind::HighCut { q } => (1.0 / q, [0.0, 0.0, 1.0]),
            Kind::Bell { q, db } => {
                let a = size(db);
                let k = 1.0 / (q * a);
                (k, [1.0, k * (a * a - 1.0), 0.0])
            }
            Kind::HighShelf { db } => {
                let (a, k) = (size(db), 1.0 / FRAC_1_SQRT_2);
                g *= a.sqrt();
                (k, [a * a, k * (1.0 - a) * a, 1.0 - a * a])
            }
        };
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a1, a2: g * a1, a3: g * g * a1, mix }
    }
}

/// How much `kind` at `hz` passes of a sine at `at`, as a factor. Frequencies as the ear has them, for
/// drawing: what little the rate bends at the top is left out.
pub fn response(kind: Kind, hz: f64, at: f64) -> f64 {
    let w = at / hz.max(1e-3);
    // The analogue filter at s = jw: (n0 - n2 w^2 + j n1 w) / (d0 - w^2 + j d1 w).
    let of = |(n0, n1, n2): (f64, f64, f64), (d0, d1): (f64, f64), w: f64| {
        (n0 - n2 * w * w).hypot(n1 * w) / (d0 - w * w).hypot(d1 * w)
    };
    match kind {
        Kind::LowCut { q } => of((0.0, 0.0, 1.0), (1.0, 1.0 / q), w),
        Kind::HighCut { q } => of((1.0, 0.0, 0.0), (1.0, 1.0 / q), w),
        Kind::Bell { q, db } => {
            let a = 10f64.powf(db / 40.0);
            of((1.0, a / q, 1.0), (1.0, 1.0 / (a * q)), w)
        }
        Kind::HighShelf { db } => {
            let (a, k) = (10f64.powf(db / 40.0), 1.0 / FRAC_1_SQRT_2);
            let w = w / a.sqrt();
            of((1.0, k * a, a * a), (1.0, k), w)
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Filter {
    low: f64,
    band: f64,
}

impl Filter {
    #[inline]
    pub fn tick(&mut self, c: &Coefs, x: f64) -> f64 {
        let v3 = x - self.low;
        let v1 = c.a1 * self.band + c.a2 * v3;
        let v2 = self.low + c.a2 * self.band + c.a3 * v3;
        self.band = 2.0 * v1 - self.band;
        self.low = 2.0 * v2 - self.low;
        c.mix[0] * x + c.mix[1] * v1 + c.mix[2] * v2
    }
}

/// A first-order all-pass, for the side of the stereo field.
#[derive(Clone, Copy, Debug, Default)]
pub struct AllPass(f64);

impl AllPass {
    pub fn coef(hz: f64, rate: f64) -> f64 {
        let t = (PI * hz / rate).tan();
        (t - 1.0) / (t + 1.0)
    }

    #[inline]
    pub fn tick(&mut self, c: f64, x: f64) -> f64 {
        let y = c * x + self.0;
        self.0 = x - c * y;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const RATE: f64 = 384_000.0;

    /// Gain for a sine, in dB.
    fn gain(mut f: impl FnMut(f64) -> f64, hz: f64) -> f64 {
        let (n, mut re, mut im) = (96_000, 0.0, 0.0);
        for i in 0..2 * n {
            let t = TAU * hz * f64::from(i) / RATE;
            let y = f(t.sin());
            if i >= n {
                re += y * t.sin();
                im += y * t.cos();
            }
        }
        20.0 * (2.0 * f64::hypot(re, im) / f64::from(n)).max(1e-9).log10()
    }

    #[test]
    fn every_kind_does_what_is_drawn() {
        let kinds = [
            (Kind::LowCut { q: FRAC_1_SQRT_2 }, 110.0),
            (Kind::HighCut { q: 0.5 }, 9000.0),
            (Kind::Bell { q: 2.2, db: 12.0 }, 900.0),
            (Kind::Bell { q: 0.6, db: -9.0 }, 2200.0),
            (Kind::HighShelf { db: 6.0 }, 6000.0),
        ];
        for (kind, hz) in kinds {
            let c = Coefs::new(kind, hz, RATE);
            for at in [60.0, 400.0, 900.0, 3000.0, 6000.0, 16_000.0] {
                let mut f = Filter::default();
                let (heard, drawn) = (gain(|x| f.tick(&c, x), at), 20.0 * response(kind, hz, at).max(1e-9).log10());
                assert!((heard - drawn).abs() < 0.25, "{kind:?} at {at}: {heard} heard, {drawn} drawn");
            }
        }
        assert!((20.0 * response(Kind::Bell { q: 3.0, db: 12.0 }, 900.0, 900.0).log10() - 12.0).abs() < 1e-9);
        assert!((20.0 * response(Kind::HighShelf { db: 6.0 }, 6000.0, 1e6).log10() - 6.0).abs() < 0.01);
    }

    #[test]
    fn an_all_pass_keeps_the_size() {
        let (c, mut f) = (AllPass::coef(700.0, RATE), AllPass::default());
        for hz in [100.0, 700.0, 5000.0] {
            assert!(gain(|x| f.tick(c, x), hz).abs() < 0.01, "{hz}");
        }
    }
}
