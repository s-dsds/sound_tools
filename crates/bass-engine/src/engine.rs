//! The engine: notes in, sound out.

use crate::params::{self, Values};
use crate::patch::Patch;
use crate::program::Program;
use crate::telemetry::Telemetry;
use std::sync::Arc;

pub struct Engine {
    /// Plain, unmodulated parameter values; write them at any time.
    pub values: Values,
    sample_rate: f64,
    max_block: usize,
    program: Arc<Program>,
}

impl Engine {
    /// Allocates everything; nothing after this allocates. Starts with [`Patch::init`].
    pub fn new(sample_rate: f64, max_block: usize) -> Self {
        let patch = Patch::init();
        Self { values: patch.values, sample_rate, max_block, program: Arc::new(Program::new(&patch)) }
    }
    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }
    pub fn max_block(&self) -> usize {
        self.max_block
    }
    pub fn program(&self) -> &Arc<Program> {
        &self.program
    }
    /// Plays `program` from now on and returns the one before, to be dropped off the audio thread.
    #[must_use = "the previous program must be dropped off the audio thread"]
    pub fn set_program(&mut self, program: Arc<Program>) -> Arc<Program> {
        std::mem::replace(&mut self.program, program)
    }
    pub fn note_on(&mut self, _key: u8, _velocity: f32) {}
    pub fn note_off(&mut self, _key: u8) {}
    /// Cuts the key's note without its release.
    pub fn choke(&mut self, _key: u8) {}
    /// Releases every key.
    pub fn all_notes_off(&mut self) {}
    /// Silence within a few milliseconds, tails included.
    pub fn all_off(&mut self) {}
    /// -1..=1.
    pub fn pitch_bend(&mut self, _bend: f32) {}
    /// 0..=1.
    pub fn mod_wheel(&mut self, _value: f32) {}
    /// 0..=1.
    pub fn pressure(&mut self, _value: f32) {}
    /// `beat` is the song position in beats at the next frame, None when the host has none or is
    /// stopped.
    pub fn transport(&mut self, _bpm: f64, _beat: Option<f64>) {}
    /// Renders the next frames, over what `left` and `right` hold.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
    }
    /// Nothing sounds and no tail rings: until the next note, `process` only writes silence.
    pub fn is_idle(&self) -> bool {
        true
    }
    pub fn telemetry(&self) -> Telemetry {
        let mut t = Telemetry::default();
        for (i, p) in params::table().iter().enumerate() {
            t.modulated[i] = p.spec.to_normalized(self.values[i]);
        }
        t
    }
    /// As new, with the same program and values.
    pub fn reset(&mut self) {}
}
