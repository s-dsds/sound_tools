//! A sound of the song's pool.

use crate::SampleId;
use serde::{Deserialize, Serialize};

/// The pool holds files, not sound: the sample editor writes a new file for each change and points the sample at
/// it, so undo is the old file, and the engine loads what the path says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub id: SampleId,
    pub name: String,
    /// Relative to the song's folder, or absolute.
    pub file: String,
    /// What the file held when it was last read, for drawing and lengths without opening it.
    pub frames: u64,
    pub rate: u32,
    pub channels: u8,
    /// The MIDI key at which it plays at its own speed.
    pub root: u8,
    pub cents: f32,
    pub looping: Option<Loop>,
    /// Frames where slices begin, sorted. The first slice begins at 0 without being listed.
    pub slices: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loop {
    pub start: u64,
    pub end: u64,
    pub mode: LoopMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoopMode {
    #[default]
    Forward,
    PingPong,
}
