//! Audio samples in memory, shared by every plugin that plays files.
//!
//! * [`sample`]: decoded audio held in memory, plus a peak pyramid for drawing.
//! * [`loader`] (feature `decode`): decoding audio files, off the audio thread only.
//! * [`slice`](mod@slice): cutting a sample at its transients or on a grid, and guessing a loop's tempo.

#[cfg(feature = "decode")]
pub mod loader;
pub mod sample;
pub mod slice;

pub use sample::{Peaks, SampleData};
