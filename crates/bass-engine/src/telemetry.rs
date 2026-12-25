//! What the editor shows of a running engine.

use crate::params::PARAMS;
use crate::patch::{Source, LFOS};

pub const SCOPE: usize = 512;

/// A snapshot. Large: take it at most about 100 times a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    /// Modulation sources of the newest voice, by [`Source::index`].
    pub sources: [f32; Source::COUNT],
    /// Control positions (0..=1) of every parameter after modulation, by table index.
    pub modulated: [f32; PARAMS],
    /// Where in its shape each LFO is, 0..=1, the Phase knob included.
    pub lfo_phase: [f32; LFOS],
    pub wobble_step: u8,
    /// Where in the current wobble the lane is, 0..=1.
    pub wobble_phase: f32,
    pub seq_step: u8,
    /// The rate key held, 0 (C6, 1/1) to 11 (B6, 1/64).
    pub wobble_key: Option<u8>,
    pub voices: u8,
    /// Peak of the output since about the last 10 ms, left and right.
    pub peak: [f32; 2],
    /// Gain in dB of the squash's bands (low, mid, high).
    pub squash_gain: [f32; 3],
    /// About two cycles of the output (mono), starting at a cycle of the newest note.
    pub scope: [f32; SCOPE],
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            sources: [0.0; Source::COUNT],
            modulated: [0.0; PARAMS],
            lfo_phase: [0.0; LFOS],
            wobble_step: 0,
            wobble_phase: 0.0,
            seq_step: 0,
            wobble_key: None,
            voices: 0,
            peak: [0.0; 2],
            squash_gain: [0.0; 3],
            scope: [0.0; SCOPE],
        }
    }
}

/// Cycles of the note in a picture.
const CYCLES: f32 = 2.0;

/// Takes pictures of the output, each starting where the newest note starts a cycle, so that a
/// steady sound stands still.
pub(crate) struct Scope {
    shown: [f32; SCOPE],
    building: [f32; SCOPE],
    taken: usize,
    /// Position in the picture of the last sample seen.
    at: f32,
    phase: f32,
    last: f32,
    sample_rate: f32,
}

impl Scope {
    pub fn new(sample_rate: f64) -> Self {
        Self { shown: [0.0; SCOPE], building: [0.0; SCOPE], taken: SCOPE, at: 0.0, phase: 0.0, last: 0.0, sample_rate: sample_rate as f32 }
    }
    pub fn clear(&mut self) {
        *self = Self::new(f64::from(self.sample_rate));
    }
    pub fn copy(&self, to: &mut [f32; SCOPE]) {
        *to = self.shown;
    }
    pub fn write(&mut self, hz: f32, out: &[[f32; crate::voice::STEP]; 2]) {
        let cycle = hz.clamp(10.0, 2000.0) / self.sample_rate;
        // Points of the picture per frame.
        let points = SCOPE as f32 * cycle / CYCLES;
        for (l, r) in out[0].iter().zip(&out[1]) {
            let x = 0.5 * (l + r);
            self.phase += cycle;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                if self.taken == SCOPE {
                    (self.taken, self.at) = (0, 0.0);
                    self.last = x;
                }
            }
            if self.taken < SCOPE {
                let to = self.at + points;
                while self.taken < SCOPE && self.taken as f32 <= to {
                    let u = (self.taken as f32 - self.at) / points;
                    self.building[self.taken] = self.last + (x - self.last) * u;
                    self.taken += 1;
                }
                self.at = to;
                self.last = x;
                if self.taken == SCOPE {
                    self.shown = self.building;
                }
            }
        }
    }
}
