//! The direct box: the instrument on its way past the amp.
//!
//! An amp and its speakers answer a little later than a cable, and around the resonance of the box they
//! turn the lows by up to half a circle. A plain cable beside them would take away the very lows it is
//! there for; so this waits as long as they do and turns its lows in the same way.

use super::shelf::Model;
use super::KNOBS;
use amp_kit::{Amp, Category};
use bass_fx::parts::{db, guard, out, peak_of, warp, Line, Lin, Pair, Tail};
use dsp_kit::spec::{Shape, Spec};

pub const MODEL: Model = Model {
    key: "direct",
    name: "Direct Box",
    category: Category::Desk,
    hint: "Takes the instrument past the amp, in step with the speakers so that the lows of both add up.",
    knobs: &[
        Spec {
            key: "turn",
            name: "Speaker",
            min: 20.0,
            max: 200.0,
            default: 46.0,
            shape: Shape::Log { decimals: 0, unit: "Hz" },
            hint: "Where the speaker beside it turns the lows round: 30 for the biggest boxes, 110 for a guitar combo.",
        },
        Spec {
            key: "wait",
            name: "Wait",
            min: 0.0,
            max: 2.0,
            default: 0.2,
            shape: Shape::Linear { decimals: 2, unit: "ms" },
            hint: "How much later than a cable the speakers are.",
        },
        Spec {
            key: "level",
            name: "Level",
            min: -24.0,
            max: 24.0,
            default: 0.0,
            shape: Shape::Linear { decimals: 1, unit: "dB" },
            hint: "Loudness after it.",
        },
    ],
    gestures: &[],
};

/// Seconds the knobs take.
const LAG: f64 = 0.012;

pub struct Direct {
    sr: f64,
    values: [f32; KNOBS],
    line: Line,
    /// Coefficient of the turn, frames to wait, gain: as they are by now; None: they jump.
    now: Option<[f64; 3]>,
    turned: Pair,
    tail: Tail,
}

impl Direct {
    pub fn new(sr: f64) -> Self {
        let mut values = [0.0; KNOBS];
        values.iter_mut().zip(MODEL.knobs).for_each(|(v, k)| *v = k.default);
        Self { sr, values, line: Line::new((0.002 * sr) as usize + 40), now: None, turned: Pair::ZERO, tail: Tail::new() }
    }

    pub fn turn(&mut self, knob: usize, value: f32) {
        if let (Some(v), Some(spec)) = (self.values.get_mut(knob), MODEL.knobs.get(knob)) {
            *v = spec.sanitize(value);
        }
    }

    pub fn value(&self, knob: usize) -> f32 {
        self.values.get(knob).copied().unwrap_or(0.0)
    }

    /// Always a whole step, so the blocks of the host do not matter.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        let [turn, wait, level, ..] = self.values.map(f64::from);
        let to = [warp(turn, self.sr), Amp::LATENCY + 0.001 * wait * self.sr, db(level)];
        let share = 1.0 - (-(n as f64) / (LAG * self.sr)).exp();
        let from = self.now.unwrap_or(to);
        let next: [f64; 3] = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share);
        self.now = Some(next);
        let [mut turn, mut wait, mut gain] = std::array::from_fn(|i| Lin::new(from[i], next[i], n));
        let input = peak_of(l, r);
        for (l, r) in l.iter_mut().zip(r.iter_mut()) {
            self.line.push(Pair::new(guard(*l), guard(*r)));
            // A delay of 1 is what has just gone in.
            let x = self.line.read(1.0 + wait.next());
            let g = turn.next();
            let step = (x - self.turned) * (g / (1.0 + g));
            let low = self.turned + step;
            self.turned = low + step;
            let y = (x - low * 2.0) * gain.next();
            (*l, *r) = (out(y.0[0]), out(y.0[1]));
        }
        self.turned.flush();
        self.tail.feed(input.max(self.turned.0[0].abs()).max(self.turned.0[1].abs()), n);
    }

    pub fn reset(&mut self) {
        self.line.clear();
        (self.now, self.turned, self.tail) = (None, Pair::ZERO, Tail::new());
    }

    pub fn idle(&self) -> bool {
        self.tail.over((0.0025 * self.sr) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_turns_the_lows_waits_and_changes_no_loudness() {
        let sr = 48_000.0;
        for hz in [30.0, 46.0, 200.0, 2000.0] {
            let mut d = Direct::new(sr);
            let x = |i: usize| (std::f64::consts::TAU * hz * i as f64 / sr).sin() as f32;
            let mut y = Vec::new();
            for step in 0..1500 {
                let (mut l, mut r) = ([0.0; 32], [0.0; 32]);
                for i in 0..32 {
                    (l[i], r[i]) = (x(step * 32 + i), 0.5 * x(step * 32 + i));
                }
                d.process(&mut l, &mut r);
                y.extend(l);
            }
            let late = &y[24_000..];
            let peak = late.iter().fold(0.0f32, |p, v| p.max(v.abs()));
            assert!((peak - 1.0).abs() < 0.01, "{hz} Hz: {peak}");
            // Far under the turn it is upside down, far over it as it was.
            let frames = Amp::LATENCY + 0.001 * 0.2 * sr;
            let then = |i: usize| (std::f64::consts::TAU * hz * (i as f64 - frames) / sr).sin() as f32;
            let same: f32 = late.iter().enumerate().map(|(i, v)| v * then(24_000 + i)).sum::<f32>() / late.len() as f32;
            assert!(if hz < 40.0 { same < 0.0 } else { hz < 150.0 || same > 0.4 }, "{hz} Hz: {same}");
        }
    }

    #[test]
    fn it_comes_to_rest() {
        let mut d = Direct::new(48_000.0);
        d.process(&mut [0.5; 32], &mut [0.5; 32]);
        assert!(!d.idle());
        (0..400).for_each(|_| d.process(&mut [0.0; 32], &mut [0.0; 32]));
        assert!(d.idle());
    }
}
