//! Ears for those who cannot hear: numbers and words about sound.
//!
//! * [`Loudness`]: integrated loudness, loudness over time and loudness range, after ITU-R BS.1770-4 and EBU Tech
//!   3341 and 3342.
//! * [`Peaks`]: true peak, samples over full scale, offset.
//! * [`Spectrum`]: levels of five bands, stereo correlation in all and below 120 Hz, the strongest partials with
//!   their notes.
//! * [`Grid`]: ten bands in short steps, from which come silences and machines in each other's way.
//! * [`repeats`]: which bars are the same, by what is written in them: noise and slow wobbles never sound twice alike.
//! * [`parts`]: the sections of a song and its machines one by one.
//! * [`Memory`]: what machines sounded like the last time, so that a mix is measured faster the second time.
//! * [`Report`]: all of that for one sound, as text and as warnings.
//!
//! Levels are in dB below a full-scale sine, which reads 0 dB; a tone at -20 dB reads -20 in its band.

mod grid;
mod loudness;
mod memory;
pub mod parts;
mod peak;
pub mod repeats;
mod report;
mod spectrum;
pub mod words;

pub use grid::{Grid, OCTAVES};
pub use loudness::Loudness;
pub use memory::{Memory, Question};
pub use peak::Peaks;
pub use report::Report;
pub use spectrum::{note_name, Partial, Spectrum, BANDS};

/// A power as a level, where a sine at full scale (power one half) is 0 dB. Silence is far down but finite.
pub fn level(power: f64) -> f64 {
    10.0 * (2.0 * power).max(1e-15).log10()
}
