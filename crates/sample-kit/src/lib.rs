//! Audio samples in memory, shared by everything that plays or edits files.
//!
//! * [`sample`]: decoded audio held in memory, plus a peak pyramid for drawing.
//! * [`peaks`]: that pyramid for big files: built in pieces, corrected after edits, kept on disk.
//! * [`loader`] (feature `decode`): decoding audio files, off the audio thread only.
//! * [`open`] (feature `decode`): opening any file at all, as audio with its marks or as raw sound.
//! * [`raw`]: any bytes as sound.
//! * [`marks`]: loops, markers and root note, and how they follow edits.
//! * [`wav`]: writing WAV files, and reading the marks back.
//! * [`slice`](mod@slice): cutting a sample at its transients or on a grid, and guessing a loop's tempo.
//! * [`onsets`]: every hit of a sound with how much it stands out, for an even sensitivity.

mod files;
#[cfg(feature = "decode")]
pub mod loader;
pub mod marks;
pub mod onsets;
#[cfg(feature = "decode")]
pub mod open;
pub mod peaks;
pub mod raw;
pub mod sample;
pub mod slice;
mod spectrum;
pub mod wav;

pub use marks::{Loop, LoopKind, Marker, Marks};
pub use sample::{Peaks, SampleData};
