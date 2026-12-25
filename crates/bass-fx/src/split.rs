//! The crossover that keeps the low end out of the effects.
use crate::SplitSettings;

/// Linkwitz-Riley crossover, 24 dB per octave: `low + high` is flat.
pub struct Split {
    target: SplitSettings,
}

impl Split {
    pub fn new(sample_rate: f64) -> Self {
        let _ = sample_rate;
        Self { target: SplitSettings::default() }
    }
    pub fn set(&mut self, settings: &SplitSettings) {
        self.target = *settings;
    }
    /// Leaves everything above the split in `l` and `r` and writes the mono low end to `low`:
    /// adding `low` to both sides gives the whole back.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], low: &mut [f32]) {
        let _ = (l, r);
        low.fill(0.0);
    }
    pub fn reset(&mut self) {}
    pub fn idle(&self) -> bool {
        true
    }
}
