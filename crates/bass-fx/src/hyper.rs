//! Chorus and a short wide space.
use crate::HyperSettings;

/// Chorus and a short wide space.
pub struct Hyper {
    target: HyperSettings,
}

impl Hyper {
    pub fn new(sample_rate: f64) -> Self {
        let _ = sample_rate;
        Self { target: HyperSettings::default() }
    }
    pub fn set(&mut self, settings: &HyperSettings) {
        self.target = *settings;
    }
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let _ = (l, r);
    }
    pub fn reset(&mut self) {}
    pub fn idle(&self) -> bool {
        true
    }
}
