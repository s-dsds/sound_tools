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
