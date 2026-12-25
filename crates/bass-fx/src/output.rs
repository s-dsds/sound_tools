//! Width, volume, clip and safety limiter.
use crate::OutputSettings;

/// Width, volume, clip and safety limiter.
pub struct Output {
    target: OutputSettings,
}

impl Output {
    pub fn new(sample_rate: f64) -> Self {
        let _ = sample_rate;
        Self { target: OutputSettings::default() }
    }
    pub fn set(&mut self, settings: &OutputSettings) {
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
