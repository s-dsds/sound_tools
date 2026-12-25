//! One of sixteen filters, stereo.
use crate::FilterSettings;

/// One of sixteen filters, stereo.
pub struct Filter {
    target: FilterSettings,
}

impl Filter {
    pub fn new(sample_rate: f64) -> Self {
        let _ = sample_rate;
        Self { target: FilterSettings::default() }
    }
    pub fn set(&mut self, settings: &FilterSettings) {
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
