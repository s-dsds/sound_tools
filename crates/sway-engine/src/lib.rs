//! Movement: chorus, ensemble, phaser, flanger and rotor as one stereo effect, linear from end to end.
//!
//! ```text
//! in -+- under Low Keep, both sides as one ------------------------------------------------- +
//!     +- above it --+-- dry (1.5 ms late when the flanger goes through zero) --------------- + - output
//!                   +-- delay line - moving voices, all-passes or microphones - tone ------- +
//! ```
//!
//! * [`params`]: the table of parameters and [`Settings`], their values.
//! * [`Sway`]: the effect. Never allocates once made; what comes out does not depend on how the audio
//!   is cut into blocks. It has no latency.
//! * [`presets`]: the factory's settings.
//! * [`moves`]: where everything stands at a moment of the movement, for the sound and for an editor.
//! * [`picture`]: what an editor draws of it.
//!
//! Nothing here bends a wave or adds noise. What a held tone gets beside it is what a moving delay must give
//! (the Doppler effect), and the delay is read by a kernel long enough that nothing else can be measured.

mod glide;
mod law;
mod line;
pub mod moves;
pub mod params;
mod phaser;
pub mod picture;
pub mod presets;
mod split;
mod sway;

pub use params::Settings;
pub use presets::{presets, Preset};
pub use sway::{Sway, Telemetry};

/// Frames between two looks at the settings, counted by the effect itself so that blocks do not matter.
pub const GRID: usize = 16;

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
