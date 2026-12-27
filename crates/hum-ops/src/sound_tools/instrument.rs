//! `instrument_set`: what a sampler machine plays.

use hum_song::{SampleId, Song};

/// The sampler instruments that play a sample, in words.
pub(super) fn players(_song: &Song, _sample: SampleId) -> Vec<String> {
    Vec::new()
}
