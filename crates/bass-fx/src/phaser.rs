//! Phaser, flanger, barber pole.
use crate::PhaserSettings;

/// Phaser, flanger, barber pole.
pub struct Phaser {
    target: PhaserSettings,
}

impl Phaser {
    pub fn new(sample_rate: f64) -> Self {
        let _ = sample_rate;
        Self { target: PhaserSettings::default() }
    }
    pub fn set(&mut self, settings: &PhaserSettings) {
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
