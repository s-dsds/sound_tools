//! What a mixing desk has on every channel and on its main bus, as one stereo effect.
//!
//! In this order, each with its own switch: input (gain, polarity, a high- and a low-pass filter), a
//! four-band equaliser with a bell behind it that moves only when its band gets loud (the tamer), a
//! compressor that may listen to a second input (the key), a shaper of fronts and tails, colour (soft
//! saturation, oversampled), stereo (width, a middle-only bass, balance), a look-ahead limiter that
//! holds the peaks between the samples too, and an output gain. The equaliser and the compressor can
//! change places.
//!
//! * [`params`]: the table of parameters and [`Settings`], their values.
//! * [`Strip`]: the effect. Never allocates once made; what comes out does not depend on how the audio
//!   is cut into blocks.
//! * [`presets`]: the factory's settings.
//! * [`watch`]: what an editor may look at while it runs.
//! * [`loudness`]: meters after ITU-R BS.1770, running and for a whole recording.
//! * [`filter`], [`input`], [`eq`], [`comp`], [`colour`]: also hold the curves an editor draws.
//! * [`spectrum`]: from the last samples to levels per frequency, for the editor's side.
//!
//! With every switch off the sound is the same bit by bit, only later by [`Strip::latency`].

pub mod colour;
pub mod comp;
pub mod dynbell;
pub mod eq;
pub mod filter;
mod glide;
pub mod input;
mod limiter;
pub mod loudness;
mod oversample;
pub mod params;
pub mod presets;
mod shape;
mod sinc;
pub mod spectrum;
mod stereo;
mod strip;
pub mod truepeak;
pub mod watch;

pub use params::Settings;
pub use presets::{presets, Preset};
pub use strip::Strip;
pub use watch::{Telemetry, Watch};

/// Frames between two looks at the settings, counted by the effect itself so that blocks do not matter.
pub const GRID: usize = 16;

/// Left and right.
pub(crate) type Frame = [f64; 2];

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

/// Takes away what is too small to matter, or no number at all.
#[inline]
pub(crate) fn flush(v: &mut f64) {
    if !(v.is_finite() && v.abs() >= 1e-30) {
        *v = 0.0;
    }
}
