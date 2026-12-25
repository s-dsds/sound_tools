//! Multiband squash.
use crate::SquashSettings;

/// Multiband squash.
pub struct Squash {
    target: SquashSettings,
}

impl Squash {
    /// What each band is being turned up or down by, in dB (low, mid, high), for meters.
    pub fn gains(&self) -> [f32; 3] {
        [0.0; 3]
    }

    pub fn new(sample_rate: f64) -> Self {
        let _ = sample_rate;
        Self { target: SquashSettings::default() }
    }
    pub fn set(&mut self, settings: &SquashSettings) {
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
