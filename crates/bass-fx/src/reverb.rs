//! Reverberation.
use crate::ReverbSettings;

/// Reverberation.
pub struct Reverb {
    target: ReverbSettings,
}

impl Reverb {
    pub fn new(sample_rate: f64) -> Self {
        let _ = sample_rate;
        Self { target: ReverbSettings::default() }
    }
    pub fn set(&mut self, settings: &ReverbSettings) {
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
