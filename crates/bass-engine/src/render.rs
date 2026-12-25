//! Sounds rendered offline.

use crate::patch::Patch;

/// A note of an offline rendering. Times are in beats from the start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderNote {
    pub beat: f64,
    pub beats: f64,
    pub key: u8,
    /// 0..=1.
    pub velocity: f32,
}

/// Plays `notes` with the song running from beat 0 at `bpm`, for `seconds`. Left and right.
pub fn render(_patch: &Patch, sample_rate: f64, _notes: &[RenderNote], _bpm: f64, seconds: f64) -> [Vec<f32>; 2] {
    let frames = (seconds.clamp(0.0, 600.0) * sample_rate) as usize;
    [vec![0.0; frames], vec![0.0; frames]]
}
