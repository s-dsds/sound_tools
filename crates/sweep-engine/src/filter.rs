//! Filters whose edge may move with every frame, in their state-variable form.

use std::f64::consts::PI;

/// Q of the halves of a filter that falls 24 dB per octave and is flat up to its edge, as 1/Q.
const GENTLE: f64 = 1.847_759;
const SHARP: f64 = 0.765_367;

/// Where an edge is, as the filters want it.
pub(crate) fn edge(hz: f64, rate: f64) -> f64 {
    (PI * hz.clamp(1.0, 0.46 * rate) / rate).tan()
}

/// 1/Q of the sharp half for a resonance of 0..=0.8.
pub(crate) fn damping(resonance: f64) -> f64 {
    SHARP * (1.0 - resonance) + 0.05 * resonance
}

pub(crate) const FLAT: f64 = SHARP;

#[derive(Clone, Copy, Debug, Default)]
struct Half {
    low: f64,
    band: f64,
}

impl Half {
    /// High and low of the input.
    #[inline]
    fn tick(&mut self, x: f64, g: f64, k: f64) -> (f64, f64) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.low;
        let band = a1 * (self.band + g * v3);
        let low = self.low + g * band;
        self.band = 2.0 * band - self.band;
        self.low = 2.0 * low - self.low;
        (x - k * band - low, low)
    }
}

/// 24 dB per octave.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Cut([Half; 2]);

impl Cut {
    #[inline]
    pub fn below(&mut self, x: f64, g: f64, damping: f64) -> f64 {
        let x = self.0[0].tick(x, g, GENTLE).1;
        self.0[1].tick(x, g, damping).1
    }

    /// What lies over the edge.
    #[inline]
    pub fn above(&mut self, x: f64, g: f64) -> f64 {
        let x = self.0[0].tick(x, g, GENTLE).0;
        self.0[1].tick(x, g, SHARP).0
    }
}
