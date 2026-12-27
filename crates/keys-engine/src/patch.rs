//! A complete sound: parameter values with a name.

use crate::params::{self, Values};
use dsp_kit::spec::Shape;

#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub name: String,
    pub category: String,
    pub values: Values,
}

impl Patch {
    /// The sound a new instance starts with.
    pub fn init() -> Self {
        Self::named("Init", "Start")
    }

    /// Every parameter at its default.
    pub fn named(name: &str, category: &str) -> Self {
        Self { name: name.into(), category: category.into(), values: params::defaults() }
    }

    /// Sets a parameter by key. Unknown keys are a mistake in the caller's source, so they panic: not
    /// for the audio thread, nor for files.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        let index = params::index_of(key).unwrap_or_else(|| panic!("no parameter {key}"));
        self.values[index] = params::table()[index].spec.sanitize(value);
        self
    }

    /// Sets a list parameter by the name of the choice; panics as [`Patch::with`] does.
    pub fn pick(self, key: &str, label: &str) -> Self {
        let index = params::index_of(key).unwrap_or_else(|| panic!("no parameter {key}"));
        let Shape::Choice(labels) = params::table()[index].spec.shape else { panic!("{key} is not a list") };
        let choice = labels.iter().position(|l| *l == label).unwrap_or_else(|| panic!("no {label} in {key}"));
        self.with(key, choice as f32)
    }

    pub fn get(&self, key: &str) -> f32 {
        params::index_of(key).map_or(0.0, |i| self.values[i])
    }

    /// Brings every value into its range.
    pub fn sanitize(&mut self) {
        for (v, p) in self.values.iter_mut().zip(params::table()) {
            *v = p.spec.sanitize(*v);
        }
    }
}
