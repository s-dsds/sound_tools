//! A plain mixer: where cables meet that are to go on together.

use super::shelf::Model;
use super::KNOBS;
use amp_kit::Category;
use bass_fx::parts::{db, guard, out, Lin};
use dsp_kit::spec::{Shape, Spec};

pub const MODEL: Model = Model {
    key: "mixer",
    name: "Mixer",
    category: Category::Desk,
    hint: "Where cables meet that go on together. It adds nothing of its own.",
    knobs: &[
        Spec {
            key: "level",
            name: "Level",
            min: -24.0,
            max: 24.0,
            default: 0.0,
            shape: Shape::Linear { decimals: 1, unit: "dB" },
            hint: "Loudness after it.",
        },
        Spec { key: "side", name: "Side", min: 0.0, max: 1.0, default: 0.5, shape: Shape::Percent, hint: "Left, middle at 50 %, or right." },
    ],
    gestures: &[],
};

/// Seconds the knobs take.
const LAG: f64 = 0.008;

pub struct Mixer {
    sr: f64,
    values: [f32; KNOBS],
    /// Gain of left and right by now; None: they jump.
    now: Option<[f64; 2]>,
}

impl Mixer {
    pub fn new(sr: f64) -> Self {
        let mut values = [0.0; KNOBS];
        values.iter_mut().zip(MODEL.knobs).for_each(|(v, k)| *v = k.default);
        Self { sr, values, now: None }
    }

    pub fn turn(&mut self, knob: usize, value: f32) {
        if let (Some(v), Some(spec)) = (self.values.get_mut(knob), MODEL.knobs.get(knob)) {
            *v = spec.sanitize(value);
        }
    }

    pub fn value(&self, knob: usize) -> f32 {
        self.values.get(knob).copied().unwrap_or(0.0)
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let [level, side, ..] = self.values.map(f64::from);
        let gain = db(level);
        let to = [gain * (2.0 - 2.0 * side).min(1.0), gain * (2.0 * side).min(1.0)];
        let from = self.now.unwrap_or(to);
        if from == [1.0; 2] && to == from {
            self.now = Some(to);
            return;
        }
        let share = 1.0 - (-(l.len() as f64) / (LAG * self.sr)).exp();
        let next: [f64; 2] = std::array::from_fn(|i| {
            let far = to[i] - from[i];
            if far.abs() < 1e-5 { to[i] } else { from[i] + far * share }
        });
        self.now = Some(next);
        for (i, x) in [l, r].into_iter().enumerate() {
            let mut gain = Lin::new(from[i], next[i], x.len());
            x.iter_mut().for_each(|x| *x = out(f64::from(guard(*x)) * gain.next()));
        }
    }

    pub fn reset(&mut self) {
        self.now = None;
    }

    pub fn idle(&self) -> bool {
        true
    }
}
