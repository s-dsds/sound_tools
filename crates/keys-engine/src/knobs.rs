//! Parameter values on their way to the sound: cleaned and smoothed, once per control step.

use crate::params::{self, Values, PARAMS};
use dsp_kit::spec::Spec;

/// Time constant.
const GLIDE: f64 = 0.010;

pub struct Knobs {
    specs: [Spec; PARAMS],
    pub values: Values,
    coef: f32,
}

impl Knobs {
    /// `step`: seconds from one call of [`Knobs::step`] to the next.
    pub fn new(step: f64) -> Self {
        let table = params::table();
        Self { specs: std::array::from_fn(|i| table[i].spec), values: params::defaults(), coef: (1.0 - (-step / GLIDE).exp()) as f32 }
    }

    pub fn step(&mut self, to: &Values) {
        for ((v, to), spec) in self.values.iter_mut().zip(to).zip(&self.specs) {
            let to = spec.sanitize(*to);
            let d = to - *v;
            // Close enough is there: then nothing has to be worked out again.
            *v = if spec.is_stepped() || d.abs() < 1e-4 * (spec.max - spec.min) { to } else { *v + d * self.coef };
        }
    }

    pub fn jump(&mut self, to: &Values) {
        for ((v, to), spec) in self.values.iter_mut().zip(to).zip(&self.specs) {
            *v = spec.sanitize(*to);
        }
    }
}
