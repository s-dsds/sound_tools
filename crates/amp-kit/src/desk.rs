//! The two filters of a dub desk: the big stepped knob that takes the lows away, 18 dB per octave
//! with a small bump where it starts, and a low-pass.

use crate::DeskSettings;
use bass_fx::parts::{clamp, guard, out, peak_of, pieces, warp, Geo, Lin, Pair, Tail};

/// Height of the bump over the corner: the two poles that share the work with the third.
const BUMP: f64 = 1.75;
/// How long the knob takes from one contact to the next, in seconds. A real one lets go for an
/// instant and thumps softly; faster than this it would only click.
const STEP: f64 = 0.004;
/// The filters rest here when they are off, out of the way.
const RESTS: [f64; 2] = [8.0, 20_000.0];

/// High-pass and low-pass, stereo.
pub struct Desk {
    sr: f64,
    target: DeskSettings,
    /// Where high-pass and low-pass stand (Hz), and how much of each is in.
    now: Option<[[f64; 2]; 2]>,
    /// One pole and two poles of the high-pass, two of the low-pass.
    one: Pair,
    two: [Pair; 2],
    low: [Pair; 2],
    tail: Tail,
}

impl Desk {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sr: sample_rate.max(8000.0),
            target: DeskSettings::default(),
            now: None,
            one: Pair::ZERO,
            two: [Pair::ZERO; 2],
            low: [Pair::ZERO; 2],
            tail: Tail::new(),
        }
    }

    pub fn set(&mut self, settings: &DeskSettings) {
        self.target = *settings;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        pieces(l, r, |l, r| self.block(l, r));
    }

    fn block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let high = clamp(self.target.highpass, 0.0, 12_000.0);
        let low = if self.target.lowpass.is_nan() { RESTS[1] } else { clamp(self.target.lowpass, 60.0, 20_000.0) };
        let goal = [
            if high < 15.0 { [RESTS[0], 0.0] } else { [high, 1.0] },
            if low > 19_900.0 { [RESTS[1], 0.0] } else { [low, 1.0] },
        ];
        let from = self.now.unwrap_or(goal);
        // Part of the way, the same share of what is left for every frame.
        let share = if self.now.is_none() { 1.0 } else { 1.0 - (-(n as f64) / (0.3 * STEP * self.sr)).exp() };
        let mut to = from;
        for (to, goal) in to.iter_mut().zip(goal) {
            to[0] *= (goal[0] / to[0]).powf(share);
            to[1] += (goal[1] - to[1]) * share;
            if (to[0] / goal[0] - 1.0).abs() < 1e-4 && (to[1] - goal[1]).abs() < 1e-4 {
                *to = goal;
            }
        }
        self.now = Some(to);
        let input = peak_of(l, r);
        if from == to && to[0][1] == 0.0 && to[1][1] == 0.0 {
            // Both off: the sound stays exactly as it is, and the filters forget.
            (self.one, self.two, self.low) = (Pair::ZERO, [Pair::ZERO; 2], [Pair::ZERO; 2]);
            for v in l.iter_mut().chain(r.iter_mut()) {
                *v = guard(*v);
            }
            self.tail.feed(input, n);
            return;
        }
        let mut g = [0, 1].map(|i| Geo::new(warp(from[i][0], self.sr), warp(to[i][0], self.sr), n));
        let mut amount = [0, 1].map(|i| Lin::new(from[i][1], to[i][1], n));
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            let x = Pair::new(guard(*l), guard(*r));
            let h = g[0].next();
            let v = (x - self.one) * (h / (1.0 + h));
            let under = self.one + v;
            self.one = under + v;
            let first = x - under;
            const K: f64 = 1.0 / BUMP;
            let high = (first - self.two[0] * (h + K) - self.two[1]) * (1.0 / (1.0 + h * (h + K)));
            let band = high * h + self.two[0];
            self.two[0] = high * h + band;
            let under = band * h + self.two[1];
            self.two[1] = band * h + under;
            let x = x + (high - x) * amount[0].next();

            let h = g[1].next();
            let k = std::f64::consts::SQRT_2;
            let band = (self.low[0] + (x - self.low[1]) * h) * (1.0 / (1.0 + h * (h + k)));
            let under = self.low[1] + band * h;
            self.low[0] = band * 2.0 - self.low[0];
            self.low[1] = under * 2.0 - self.low[1];
            let y = x + (under - x) * amount[1].next();
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
        }
        self.one.flush();
        self.two.iter_mut().chain(&mut self.low).for_each(Pair::flush);
        self.tail.feed(input.max(peak_of(l, r)), n);
    }

    pub fn reset(&mut self) {
        self.now = None;
        (self.one, self.two, self.low) = (Pair::ZERO, [Pair::ZERO; 2], [Pair::ZERO; 2]);
        self.tail = Tail::new();
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.08 * self.sr) as usize)
    }
}
