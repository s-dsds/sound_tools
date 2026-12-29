//! Spaces: a room, a chamber, a plate and a hall as one stereo effect, linear from end to end.
//!
//! ```text
//! in - low and high cut - pre-delay -+- cloud of single reflections - 4 all-passes --------------- early -+
//!                                    +- 4 all-passes - 16 long lines, each into all, with losses -- late -+- gate - duck - width - mix
//! ```
//!
//! * [`params`]: the table of parameters and [`Settings`], their values.
//! * [`Space`]: the effect. Never allocates once made; what comes out does not depend on how the audio
//!   is cut into blocks. It has no latency.
//! * [`presets`]: the factory's settings.
//! * [`picture`]: what an editor draws, computed from the settings alone.
//!
//! A net of short lines has few tones to ring at, and rings at them: that is the metal in cheap rooms. So the
//! lines here are long for every kind and size, more than a second in all, and what makes a room small is
//! the cloud in front of them and how fast everything dies away.

mod front;
mod gate;
mod glide;
mod kind;
mod lines;
mod loss;
pub mod params;
mod past;
pub mod picture;
pub mod presets;
mod space;

pub use params::Settings;
pub use presets::{presets, Preset};
pub use space::{Space, Telemetry};

/// Frames between two looks at the settings, counted by the effect itself so that blocks do not matter.
pub const GRID: usize = 16;

/// Left and right, row by row.
pub(crate) type Rows = [[f64; GRID]; 2];

/// An amplitude from decibels.
#[inline]
pub fn gain(db: f64) -> f64 {
    // 2^(db / (20 log10 2)): quicker than a power of ten.
    (db * 0.166_096_404_744_368_12).exp2()
}

/// Decibels from an amplitude, not below -200.
#[inline]
pub fn db(gain: f64) -> f64 {
    20.0 * gain.abs().max(1e-10).log10()
}
