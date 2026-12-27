//! A sound of the song's pool.

use crate::serial::is_default;
use crate::SampleId;
use serde::{Deserialize, Serialize};

/// The pool holds files, not sound: the sample editor writes a new file for each change and points the sample at
/// it, so undo is the old file, and the engine loads what the path says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub id: SampleId,
    #[serde(default)]
    pub name: String,
    /// Relative to the song's folder, or absolute.
    pub file: String,
    /// What the file held when it was last read, for drawing and lengths without opening it.
    #[serde(default)]
    pub frames: u64,
    #[serde(default = "usual_rate")]
    pub rate: u32,
    #[serde(default = "stereo")]
    pub channels: u8,
    /// The MIDI key at which it plays at its own speed.
    #[serde(default = "middle_c")]
    pub root: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub cents: f32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub looping: Option<Loop>,
    /// Frames where slices begin, sorted. The first slice begins at 0 without being listed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub slices: Vec<u64>,
}

fn usual_rate() -> u32 {
    48_000
}

fn stereo() -> u8 {
    2
}

fn middle_c() -> u8 {
    60
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loop {
    pub start: u64,
    pub end: u64,
    #[serde(default)]
    pub mode: LoopMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopMode {
    #[default]
    Forward,
    PingPong,
}
