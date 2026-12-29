//! What an instrument does to a note, measured, so that the player can blow it in tune.
//!
//! On the real thing lips, reed and bell pull a note away from what the length of the tube says,
//! by an amount that depends on the note and on how hard it is blown, and players learn to make up
//! for it. The rows were measured on the models themselves by `examples/horns-calibrate.rs`; run it again
//! after any change to the instruments.

/// Breaths at which the notes were measured.
pub const BREATHS: usize = 5;
/// Rate at which they were.
pub const RATE: f64 = 96_000.0;

/// One key: cents by which it sounds too high at breaths 0, 1/4, 1/2, 3/4 and 1, and its loudness
/// at 3/4 in dB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row(pub [f32; BREATHS], pub f32);

impl Row {
    /// Cents too high at `breath`.
    pub fn cents(&self, breath: f64) -> f64 {
        let x = breath.clamp(0.0, 1.0) * (BREATHS - 1) as f64;
        let i = (x as usize).min(BREATHS - 2);
        let f = x - i as f64;
        f64::from(self.0[i]) * (1.0 - f) + f64::from(self.0[i + 1]) * f
    }
}

include!("tuning_table.rs");
include!("tuning_clean.rs");
