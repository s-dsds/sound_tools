//! What a wave goes through at the stopped end of the string: everything that happens to it on a
//! whole round trip, in one place. It loses a little (more at high frequencies), and high
//! frequencies come back early because the string is stiff.
//!
//! Every state here settles at the input's value when the input stands still, whatever the
//! coefficients: so they may glide, and the string may be let go of ([`crate::waves`]), without
//! a trace.

use crate::pair::Pair;
use std::f64::consts::{LN_10, TAU};

/// One-pole low-passes that make up the loss of the highs.
const STAGES: usize = 3;
/// Allpass sections, which bend the partials apart. More would follow the stiffness further up but
/// not better below, and their delay is string nobody can touch.
const SECTIONS: usize = 4;

/// Share of what a hand is to take that it takes from the lows, here and once more at the bridge. Fingers
/// that go soft have the highs first: the lows take up to twice as long as is said, the highs a half.
const HAND: f64 = 0.3;

/// How a string loses its sound on one round trip.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Loss {
    /// Seconds for a very low partial to fall 60 dB, per direction of motion.
    pub t60: Pair,
    /// Frequency whose partials would fall 60 dB in one second by the loss of the highs alone,
    /// which grows with the square of the frequency.
    pub highs: f64,
    /// Part of its energy that friction takes in one radian of every partial, high or low: windings
    /// that rub, dirt between them, flesh. It is one over the quality of the partials.
    pub friction: f64,
    /// Lost at the stop itself, in nepers at each reflection: flesh takes more than a fret.
    pub stop: Pair,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Coefs {
    /// Speed of the loss low-passes.
    follow: f64,
    /// Speed of the follower under the highs, and what friction leaves of them.
    rub: f64,
    rubbed: f64,
    /// Speed of the slow follower under the fundamental, and what is left of everything above it.
    slow: f64,
    keep: Pair,
    /// Allpass coefficient.
    bend: f64,
    /// What a hand takes at the bridge at the same time.
    pub hush: f64,
}

impl Default for Coefs {
    fn default() -> Self {
        Self { follow: 1.0, rub: 1.0, rubbed: 1.0, slow: 0.01, keep: Pair::both(1.0), bend: 0.0, hush: 0.0 }
    }
}

impl Coefs {
    /// What to add at each of `steps` samples to get to `to`.
    pub fn steps_to(&self, to: &Coefs, steps: usize) -> Coefs {
        let x = 1.0 / steps as f64;
        Coefs {
            follow: (to.follow - self.follow) * x,
            rub: (to.rub - self.rub) * x,
            rubbed: (to.rubbed - self.rubbed) * x,
            slow: (to.slow - self.slow) * x,
            keep: (to.keep - self.keep) * x,
            bend: (to.bend - self.bend) * x,
            hush: (to.hush - self.hush) * x,
        }
    }
    #[inline(always)]
    pub fn add(&mut self, step: &Coefs) {
        self.follow += step.follow;
        self.rub += step.rub;
        self.rubbed += step.rubbed;
        self.slow += step.slow;
        self.keep += step.keep;
        self.bend += step.bend;
        self.hush += step.hush;
    }
}

/// Delay of an allpass section in samples at `w` radians per sample, over its fixed two.
fn bend_delay(bend: f64, (sin, cos): (f64, f64), w: f64) -> f64 {
    2.0 * (bend * sin).atan2(1.0 - bend * cos) / w
}

impl Coefs {
    /// For a round trip of `period` samples (the first partial's) of a string whose partials lie
    /// at n * sqrt(1 + stiffness n^2).
    pub fn new(period: f64, stiffness: f64, loss: &Loss, rate: f64) -> Self {
        let w1 = TAU / period;
        let trip = period / rate;
        // exp(-highs f^2) from a few one-poles. They fall short of it far up, where the exact
        // shape is of no use to anybody; a little extra puts the middle right.
        let mut per_w2 = 3.0 * LN_10 * trip * (rate / (TAU * loss.highs)).powi(2);
        // Friction grows evenly with the frequency. A shelf does that well enough from a third of its
        // corner to twice as far, and what it lacks above that the low-passes may add.
        let corner = (12.0 / trip).clamp(700.0, 2400.0) * TAU / rate;
        let by_corner = 0.5 * loss.friction * corner * period;
        per_w2 += 0.13 * by_corner / (corner * corner);
        let rub = 1.0 - (-corner).exp();
        let rubbed = (-2.0 * by_corner).exp();
        let r = (2.0 * per_w2 / STAGES as f64 * 1.03).min(4000.0);
        let pole = 2.0 * r / ((2.0 * r + 1.0) + (4.0 * r + 1.0).sqrt());
        // The even loss leaves standing still alone (a string held aside stays there), so it is a
        // shelf from two octaves under the first partial.
        let slow = 1.0 - (-w1 / 4.0).exp();
        let left = |d: usize| {
            let gone = 1.0 - (-(3.0 * LN_10 * trip / loss.t60.0[d]) - loss.stop.0[d]).exp();
            (1.0 - gone * 17.0 / 16.0).max(0.0)
        };
        let mut c = Self { follow: 1.0 - pole, rub, rubbed, slow, keep: Pair([left(0), left(1)]), bend: 0.0, hush: 0.0 };
        // Stiffness: match the delay exactly at the first partial and at one near the twelfth. That
        // keeps those between within a few cents; higher ones fall behind, and die first.
        let mut n = (13.0 - 2500.0 * stiffness).clamp(9.0, 13.0).round();
        let mut wn;
        loop {
            wn = w1 * n * ((1.0 + stiffness * n * n) / (1.0 + stiffness)).sqrt();
            if wn < 0.9 || n <= 3.0 {
                break;
            }
            n -= 1.0;
        }
        let want = period * (1.0 - ((1.0 + stiffness) / (1.0 + stiffness * n * n)).sqrt());
        let lows = (c.phase(w1, 1) - w1 * 2.0 * SECTIONS as f64) / w1;
        let highs = (c.phase(wn, 1) - wn * 2.0 * SECTIONS as f64) / wn;
        let each = (want - (lows - highs)) / SECTIONS as f64;
        c.bend = solve_bend(each, w1, wn);
        c
    }

    /// How far a sine of `w` radians per sample is held back, in radians, in one direction.
    pub fn phase(&self, w: f64, direction: usize) -> f64 {
        let (sin, cos) = w.sin_cos();
        let pole = 1.0 - self.follow;
        let lows = STAGES as f64 * (pole * sin).atan2(1.0 - pole * cos) + shelf(self.rubbed, self.rub, (sin, cos)).1;
        let slow = shelf(self.keep.0[direction], self.slow, (sin, cos)).1;
        lows + slow + SECTIONS as f64 * (2.0 * w + w * bend_delay(self.bend, (sin, cos), w))
    }

    /// What is left of a sine after one trip.
    #[cfg(test)]
    pub fn gain(&self, w: f64, direction: usize) -> f64 {
        let (sin, cos) = w.sin_cos();
        let pole = 1.0 - self.follow;
        let low = self.follow / (1.0 - 2.0 * pole * cos + pole * pole).sqrt();
        let slow = shelf(self.keep.0[direction], self.slow, (sin, cos)).0;
        low.powi(STAGES as i32) * slow * shelf(self.rubbed, self.rub, (sin, cos)).0
    }

    pub fn slow(&self) -> f64 {
        self.slow
    }

    /// Delay in samples of something that hardly moves.
    pub fn still_delay(&self) -> Pair {
        let each = 2.0 / (1.0 - self.bend);
        let lows = STAGES as f64 * (1.0 - self.follow) / self.follow + (1.0 - self.rubbed) * (1.0 - self.rub) / self.rub;
        let fixed = lows + SECTIONS as f64 * each;
        Pair::both(fixed) + (Pair::both(1.0) - self.keep) * ((1.0 - self.slow) / self.slow)
    }

    /// The same end under a hand that takes about so much in a round trip: the highs at once, the lows
    /// (of which the bridge takes the other half) little by little.
    pub fn damped(mut self, nepers: f64) -> Self {
        // More than that is not to be had in one go. A bound with a corner would be heard as a click.
        let soft = |x: f64| x / (1.0 + x.powi(6)).powf(1.0 / 6.0);
        let nepers = 3.0 * soft(nepers / 3.0);
        self.hush = 1.0 - (-HAND * nepers).exp();
        self.keep = self.keep * (1.0 - self.hush);
        self.rubbed *= (-1.5 * nepers).exp();
        self.follow *= 1.0 / (1.0 + 0.4 * nepers);
        // Lower, or it would bend the pitch.
        self.slow /= 1.0 + 3.0 * soft(3.0 * nepers);
        self
    }
}

/// Gain and lag (radians) of something that keeps all of what a follower of this `speed` lets through
/// and `keep` of the rest: keep + (1 - keep) speed / (1 - (1 - speed) z^-1).
pub(crate) fn shelf(keep: f64, speed: f64, (sin, cos): (f64, f64)) -> (f64, f64) {
    let q = 1.0 - speed;
    let (re, im) = (1.0 - q * cos, q * sin);
    let k = (1.0 - keep) * speed / (re * re + im * im);
    let (re, im) = (keep + k * re, k * im);
    ((re * re + im * im).sqrt(), im.atan2(re))
}

/// The allpass coefficient that delays `w1` by `more` samples more than `wn`.
fn solve_bend(more: f64, w1: f64, wn: f64) -> f64 {
    if more <= 1e-9 {
        return 0.0;
    }
    let (a, b) = (w1.sin_cos(), wn.sin_cos());
    let f = |bend: f64| bend_delay(bend, a, w1) - bend_delay(bend, b, wn) - more;
    let (mut low, mut high) = (0.0f64, 0.985f64);
    if f(high) < 0.0 {
        return high;
    }
    // Regula falsi with halving: a handful of steps, never leaves its bracket.
    let (mut f_low, mut f_high) = (-more, f(high));
    let mut x = 0.0;
    for step in 0..24 {
        x = if step % 3 == 2 { 0.5 * (low + high) } else { (low * f_high - high * f_low) / (f_high - f_low) };
        let y = f(x);
        if y.abs() < 1e-7 * more.max(1.0) || high - low < 1e-12 {
            break;
        }
        if y < 0.0 {
            (low, f_low) = (x, y);
        } else {
            (high, f_high) = (x, y);
        }
    }
    x
}

/// The state of it.
#[derive(Clone, Debug)]
pub(crate) struct End {
    low: [Pair; STAGES],
    rub: Pair,
    slow: Pair,
    /// Input and output of every section, one and two samples ago; `turn` says which is which.
    past: [[Pair; SECTIONS + 1]; 2],
    turn: usize,
}

impl End {
    /// Standing still at `level`.
    pub fn at(level: Pair) -> Self {
        Self { low: [level; STAGES], rub: level, slow: level, past: [[level; SECTIONS + 1]; 2], turn: 0 }
    }

    /// One sample. The sections pass their results on with a sample's delay (it is part of the
    /// round trip like any other), so the processor need not wait for one to begin the next.
    #[inline(always)]
    pub fn tick(&mut self, c: &Coefs, x: Pair) -> Pair {
        let mut v = x;
        for s in &mut self.low {
            *s += (v - *s) * c.follow;
            v = *s;
        }
        self.rub += (v - self.rub) * c.rub;
        v = self.rub + (v - self.rub) * c.rubbed;
        self.slow += (v - self.slow) * c.slow;
        v = self.slow + (v - self.slow) * c.keep;
        let (a, b) = self.past.split_at_mut(1);
        let (one, two) = if self.turn == 0 { (&a[0], &mut b[0]) } else { (&b[0], &mut a[0]) };
        self.turn ^= 1;
        // y[n] = x[n-1] + bend (y[n-1] - x[n]) for each section.
        let mut new = [Pair::ZERO; SECTIONS];
        for i in 0..SECTIONS {
            new[i] = two[i] + (one[i + 1] - one[i]) * c.bend;
        }
        two[0] = v;
        two[1..].copy_from_slice(&new);
        new[SECTIONS - 1]
    }

    /// Adds what the state would be if `x + slope * n` (n = 0 at the next sample) had been coming
    /// in for ever.
    pub fn add_ramp(&mut self, c: &Coefs, x: Pair, slope: Pair) {
        let mut v = x - slope;
        for s in &mut self.low {
            v -= slope * ((1.0 - c.follow) / c.follow);
            *s += v;
        }
        let lag = slope * ((1.0 - c.rub) / c.rub);
        self.rub += v - lag;
        v = v - lag * (1.0 - c.rubbed);
        let lag = slope * ((1.0 - c.slow) / c.slow);
        self.slow += v - lag;
        v = v - lag * (Pair::both(1.0) - c.keep);
        let (one, two) = (self.turn, self.turn ^ 1);
        for i in 0..=SECTIONS {
            self.past[one][i] += v;
            self.past[two][i] += v - slope;
            if i < SECTIONS {
                v -= slope * (2.0 / (1.0 - c.bend));
            }
        }
    }

    /// The follower of what stands still, which outlasts everything else here.
    pub fn slow_state(&self) -> Pair {
        self.slow
    }
    pub fn set_slow_state(&mut self, slow: Pair) {
        self.slow = slow;
    }

    pub fn shift(&mut self, by: Pair) {
        self.each(|p| p + by);
    }
    pub fn scale(&mut self, by: f64) {
        self.each(|p| p * by);
    }
    fn each(&mut self, f: impl Fn(Pair) -> Pair) {
        self.low.iter_mut().for_each(|p| *p = f(*p));
        self.rub = f(self.rub);
        self.slow = f(self.slow);
        self.past.iter_mut().flatten().for_each(|p| *p = f(*p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loss() -> Loss {
        Loss { t60: Pair([4.0, 5.0]), highs: 900.0, friction: 0.002, stop: Pair::ZERO }
    }

    /// Gain and delay in radians measured with a sine.
    fn measure(c: &Coefs, w: f64) -> (f64, f64) {
        let mut end = End::at(Pair::ZERO);
        let settle = 60_000;
        let n = (TAU / w * (20_000.0 * w / TAU).ceil()).round() as usize;
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..settle + n {
            let (sin, cos) = (w * i as f64).sin_cos();
            let y = end.tick(c, Pair::both(sin)).0[1];
            if i >= settle {
                re += y * sin;
                im -= y * cos;
            }
        }
        let (re, im) = (re * 2.0 / n as f64, im * 2.0 / n as f64);
        ((re * re + im * im).sqrt(), im.atan2(re))
    }

    #[test]
    fn the_formulas_for_gain_and_delay_are_what_it_does() {
        for (period, stiffness) in [(2330.0, 4e-4), (291.0, 2e-5), (97.0, 1e-4)] {
            let c = Coefs::new(period, stiffness, &loss(), 96_000.0);
            for n in [1.0, 5.0] {
                let w = TAU * n / period;
                let (gain, late) = measure(&c, w);
                assert!((gain / c.gain(w, 1) - 1.0).abs() < 1e-3, "{gain} {}", c.gain(w, 1));
                let off = (late - c.phase(w, 1)).rem_euclid(TAU);
                assert!(off.min(TAU - off) < 2e-3, "period {period}, partial {n}: {off}");
            }
        }
    }

    #[test]
    fn a_ramp_that_was_always_there_leaves_no_trace_when_added() {
        let c = Coefs::new(1000.0, 3e-4, &loss(), 96_000.0);
        let slope = Pair([1e-3, -2e-3]);
        let mut end = End::at(Pair::ZERO);
        end.add_ramp(&c, Pair::both(1.0), slope);
        for n in 0..200 {
            let y = end.tick(&c, Pair::both(1.0) + slope * n as f64);
            let want = Pair::both(1.0) + slope * n as f64 - slope * c.still_delay();
            assert!((y - want).0.iter().all(|v| v.abs() < 1e-9), "{n}: {y:?} {want:?}");
        }
    }
}
