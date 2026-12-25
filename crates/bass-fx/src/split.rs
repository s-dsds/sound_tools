//! Crossovers, and the one that keeps the low end out of the effects.

use crate::tools::{clamp, guard, out, peak_of, pieces, warp, Geo, Pair, Tail};
use crate::SplitSettings;
use std::f64::consts::SQRT_2;

/// Linkwitz-Riley crossover, 24 dB per octave. Low and high add up to an allpass: flat, with the
/// phases turned around the crossover.
#[derive(Clone, Copy, Default)]
pub(crate) struct Crossover {
    s: [Pair; 6],
}

/// `g` with what follows from it, for a Butterworth pair of poles.
#[derive(Clone, Copy)]
pub(crate) struct Corner {
    g: f64,
    a: f64,
}

impl Corner {
    #[inline(always)]
    pub fn of(g: f64) -> Self {
        Self { g, a: 1.0 / (1.0 + g * (g + SQRT_2)) }
    }
}

/// Low, band, high of one Butterworth step.
#[inline(always)]
fn step(x: Pair, s: &mut [Pair], c: Corner) -> [Pair; 3] {
    let v3 = x - s[1];
    let band = (s[0] + v3 * c.g) * c.a;
    let low = s[1] + band * c.g;
    s[0] = band * 2.0 - s[0];
    s[1] = low * 2.0 - s[1];
    [low, band, x - band * SQRT_2 - low]
}

impl Crossover {
    /// (low, high)
    #[inline(always)]
    pub fn tick(&mut self, x: Pair, c: Corner) -> (Pair, Pair) {
        let [low, _, high] = step(x, &mut self.s[0..2], c);
        let [low, ..] = step(low, &mut self.s[2..4], c);
        let [.., high] = step(high, &mut self.s[4..6], c);
        (low, high)
    }

    /// Turns phases exactly as splitting and adding up again would.
    #[inline(always)]
    pub fn turn(&mut self, x: Pair, c: Corner) -> Pair {
        let [_, band, _] = step(x, &mut self.s[0..2], c);
        x - band * (2.0 * SQRT_2)
    }

    pub fn flush(&mut self) {
        self.s.iter_mut().for_each(Pair::flush);
    }
}

/// Linkwitz-Riley crossover, 24 dB per octave, with a mono low end: `low + high` is flat.
pub struct Split {
    sr: f64,
    target: SplitSettings,
    g: Option<f64>,
    cross: Crossover,
    tail: Tail,
}

impl Split {
    pub fn new(sample_rate: f64) -> Self {
        Self { sr: sample_rate.max(8000.0), target: SplitSettings::default(), g: None, cross: Crossover::default(), tail: Tail::new() }
    }

    pub fn set(&mut self, settings: &SplitSettings) {
        self.target = *settings;
    }

    /// Leaves everything above the split in `l` and `r` and writes the mono low end to `low`:
    /// adding `low` to both sides gives the whole back.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], low: &mut [f32]) {
        let mut rest = low;
        pieces(l, r, |l, r| {
            let taken = std::mem::take(&mut rest);
            let (low, after) = taken.split_at_mut(l.len().min(taken.len()));
            rest = after;
            self.block(l, r, low);
        });
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32], low: &mut [f32]) {
        let input = peak_of(l, r);
        let to = warp(clamp(self.target.freq, 40.0, 400.0), self.sr);
        let mut g = Geo::new(self.g.replace(to).unwrap_or(to), to, l.len());
        for ((l, r), low) in l.iter_mut().zip(r.iter_mut()).zip(low) {
            let (under, over) = self.cross.tick(Pair::new(guard(*l), guard(*r)), Corner::of(g.next()));
            *low = out(0.5 * (under.0[0] + under.0[1]));
            *l = out(over.0[0]);
            *r = out(over.0[1]);
        }
        self.cross.flush();
        self.tail.feed(input, l.len());
    }

    pub fn reset(&mut self) {
        self.g = None;
        self.cross = Crossover::default();
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        // At 40 Hz it rings down by 100 dB in under a tenth of a second.
        self.tail.over((0.1 * self.sr) as usize)
    }
}
