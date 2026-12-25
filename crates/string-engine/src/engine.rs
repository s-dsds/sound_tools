//! Notes in, sound out. (A silent stand-in with the final interface, so the shell can be built;
//! see docs/design/strings.md for what it will do.)

use crate::kind::Kind;
use crate::params::Values;
use crate::patch::Grooves;
use crate::telemetry::Telemetry;

pub struct Engine {
    telemetry: Telemetry,
}

impl Engine {
    /// Blocks longer than `max_block` work too.
    pub fn new(_kind: Kind, _sample_rate: f64, _max_block: usize) -> Self {
        Self { telemetry: Telemetry::default() }
    }
    pub fn set_values(&mut self, _values: &Values) {}
    pub fn set_grooves(&mut self, _grooves: &Grooves) {}
    pub fn note_on(&mut self, _key: u8, _velocity: f32) {}
    pub fn note_off(&mut self, _key: u8) {}
    /// Ends a note at once, without its release.
    pub fn choke(&mut self, _key: u8) {}
    pub fn all_notes_off(&mut self) {}
    /// Silence at once, tails too.
    pub fn all_off(&mut self) {}
    /// -1..=1 of the bend range.
    pub fn pitch_bend(&mut self, _bend: f32) {}
    pub fn mod_wheel(&mut self, _value: f32) {}
    pub fn pressure(&mut self, _value: f32) {}
    /// Tempo, and the song position in beats at the start of the next block; None: not running.
    pub fn transport(&mut self, _bpm: f64, _beat: Option<f64>) {}
    /// Replaces what is in `left` and `right`.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.0);
        right.fill(0.0);
    }
    /// Nothing sounds and nothing will until the next event.
    pub fn is_idle(&self) -> bool {
        true
    }
    pub fn reset(&mut self) {}
    pub fn telemetry(&self) -> Telemetry {
        self.telemetry
    }
}
