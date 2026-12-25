//! Stereo echo.
use crate::DelaySettings;

/// Stereo echo.
pub struct Delay {
    target: DelaySettings,
}

impl Delay {
    /// Longest echo, in seconds.
    pub const MAX_SECONDS: f64 = 16.0;

    pub fn new(sample_rate: f64) -> Self {
        let _ = sample_rate;
        Self { target: DelaySettings::default() }
    }
    pub fn set(&mut self, settings: &DelaySettings) {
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
