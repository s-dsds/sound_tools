//! Low shelf, bell, high shelf. Flat settings leave the sound exactly as it is.

use crate::tools::{clamp, guard, out, peak_of, pieces, warp, Geo, Lin, Pair, Tail};
use crate::EqSettings;
use std::array::from_fn;

/// One band as a state-variable filter: tuning, damping, and how input, band and low add up.
#[derive(Clone, Copy, PartialEq)]
struct Band {
    g: f64,
    k: f64,
    mix: [f64; 3],
}

fn sound(s: &EqSettings, sr: f64) -> [Band; 3] {
    // Square root of the gain, as the usual shelf and bell formulas want it.
    let amp = |db: f32| 10f64.powf(clamp(db, -18.0, 18.0) / 40.0);
    const SHELF: f64 = std::f64::consts::SQRT_2;
    let (low, mid, high) = (amp(s.low), amp(s.mid), amp(s.high));
    let bell = 1.0 / (clamp(s.mid_q, 0.3, 12.0) * mid);
    [
        Band {
            g: warp(clamp(s.low_freq, 30.0, 600.0), sr) / low.sqrt(),
            k: SHELF,
            mix: [1.0, SHELF * (low - 1.0), low * low - 1.0],
        },
        Band { g: warp(clamp(s.mid_freq, 100.0, 10_000.0), sr), k: bell, mix: [1.0, bell * (mid * mid - 1.0), 0.0] },
        Band {
            g: warp(clamp(s.high_freq, 1000.0, 16_000.0), sr) * high.sqrt(),
            k: SHELF,
            mix: [high * high, SHELF * (1.0 - high) * high, 1.0 - high * high],
        },
    ]
}

/// Three-band equalizer.
pub struct Eq {
    sr: f64,
    target: EqSettings,
    now: Option<(EqSettings, [Band; 3])>,
    s: [[Pair; 2]; 3],
    tail: Tail,
}

impl Eq {
    pub fn new(sample_rate: f64) -> Self {
        Self { sr: sample_rate.max(8000.0), target: EqSettings::default(), now: None, s: [[Pair::ZERO; 2]; 3], tail: Tail::new() }
    }

    pub fn set(&mut self, settings: &EqSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let to = match &self.now {
            Some((was, sound)) if *was == self.target => *sound,
            _ => sound(&self.target, self.sr),
        };
        let from = self.now.replace((self.target, to)).map_or(to, |(_, s)| s);
        let mut g: [Geo; 3] = from_fn(|b| Geo::new(from[b].g, to[b].g, n));
        let mut k: [Lin; 3] = from_fn(|b| Lin::new(from[b].k, to[b].k, n));
        let mut mix: [[Lin; 3]; 3] = from_fn(|b| from_fn(|i| Lin::new(from[b].mix[i], to[b].mix[i], n)));
        let input = peak_of(l, r);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let mut x = Pair::new(guard(*l), guard(*r));
            for b in 0..3 {
                let (g, k, s, mix) = (g[b].next(), k[b].next(), &mut self.s[b], &mut mix[b]);
                let a = 1.0 / (1.0 + g * (g + k));
                let band = (s[0] + (x - s[1]) * g) * a;
                let low = s[1] + band * g;
                s[0] = band * 2.0 - s[0];
                s[1] = low * 2.0 - s[1];
                x = x * mix[0].next() + band * mix[1].next() + low * mix[2].next();
            }
            *l = out(x.0[0]);
            *r = out(x.0[1]);
        }
        self.s.iter_mut().flatten().for_each(Pair::flush);
        self.tail.feed(input.max(peak_of(l, r)), n);
    }

    pub fn reset(&mut self) {
        self.now = None;
        self.s = [[Pair::ZERO; 2]; 3];
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.05 * self.sr) as usize)
    }
}
