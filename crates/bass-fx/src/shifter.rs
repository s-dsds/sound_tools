//! Single-sideband frequency shifter.
use crate::ShifterSettings;

/// Single-sideband frequency shifter.
pub struct Shifter {
    target: ShifterSettings,
}

impl Shifter {
    pub fn new(sample_rate: f64) -> Self {
        let _ = sample_rate;
        Self { target: ShifterSettings::default() }
    }
    pub fn set(&mut self, settings: &ShifterSettings) {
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
