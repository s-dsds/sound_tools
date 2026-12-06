//! Audio samples in memory, shared by every plugin that plays files.
//!
//! * [`sample`]: decoded audio held in memory, plus a peak pyramid for drawing.
//! * [`loader`] (feature `decode`): decoding audio files, off the audio thread only.

#[cfg(feature = "decode")]
pub mod loader;
pub mod sample;

pub use sample::{Peaks, SampleData};
