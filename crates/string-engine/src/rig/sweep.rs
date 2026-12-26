//! The long phaser: twelve stages and six notches, deep and vocal. The factory sounds of the first days have
//! it; the pedal of [`amp_kit`] has four stages and is a gentler thing.

use super::shelf::Model;
use super::KNOBS;
use amp_kit::Category;
use bass_fx::{Phaser, PhaserKind, PhaserSettings};
use dsp_kit::spec::{Shape, Spec};

const fn pct(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default, shape: Shape::Percent, hint }
}

pub const MODEL: Model = Model {
    key: "phaser12",
    name: "Long Phaser",
    category: Category::Pedals,
    hint: "Twelve stages in a row: six deep notches that wander together, almost a voice.",
    knobs: &[
        Spec {
            key: "rate",
            name: "Rate",
            min: 0.03,
            max: 8.0,
            default: 0.4,
            shape: Shape::Log { decimals: 2, unit: "Hz" },
            hint: "Sweeps per second.",
        },
        pct("depth", "Depth", 0.7, "How far it sweeps."),
        Spec {
            key: "center",
            name: "Middle",
            min: 100.0,
            max: 4000.0,
            default: 850.0,
            shape: Shape::Log { decimals: 0, unit: "Hz" },
            hint: "Around where it sweeps: 480 gives a bass something to phase, 850 is right for chords.",
        },
        pct("feedback", "Singing", 0.17, "Soft, or sharp and vocal."),
        pct("mix", "Mix", 0.5, "Deepest in the middle."),
    ],
    gestures: &[],
};

/// It has one channel, as the pedals have.
pub struct Sweep {
    values: [f32; KNOBS],
    unit: Phaser,
}

impl Sweep {
    pub fn new(sr: f64) -> Self {
        let mut values = [0.0; KNOBS];
        values.iter_mut().zip(MODEL.knobs).for_each(|(v, k)| *v = k.default);
        Self { values, unit: Phaser::new(sr) }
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
        let [rate, depth, center, feedback, mix, ..] = self.values;
        self.unit.set(&PhaserSettings { kind: PhaserKind::Phaser, rate, depth, center, feedback, mix });
        self.unit.process(l, r);
        // The unit runs its right side ahead; that would make a bass wide, so both get the left one.
        r.copy_from_slice(l);
    }

    pub fn reset(&mut self) {
        self.unit.reset();
    }

    pub fn idle(&self) -> bool {
        self.unit.idle()
    }
}
