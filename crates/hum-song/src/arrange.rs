//! The arrangement: lanes of clips and envelopes over the song's time.

use crate::{CableId, ClipId, EnvelopeId, LaneId, MachineId, ParamTarget, PatternId, SampleId};
use serde::{Deserialize, Serialize};

/// One row of the horizontal timeline, one column of the tracker's sequence view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    pub id: LaneId,
    pub name: String,
    pub muted: bool,
    pub solo: bool,
    /// The tape machine that plays this lane's audio clips. A lane of patterns only has none.
    pub tape: Option<MachineId>,
    /// In any order; they may overlap.
    pub clips: Vec<Clip>,
    pub envelopes: Vec<Envelope>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ClipId,
    /// Beats from the start of the song.
    pub start: f64,
    /// Beats.
    pub length: f64,
    pub muted: bool,
    pub content: ClipContent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ClipContent {
    /// Plays the pattern from `first_row`, and again from its top for as long as the clip lasts.
    Pattern { pattern: PatternId, first_row: u32 },
    Audio(AudioClip),
}

/// A piece of a sample of the pool on the timeline. It plays at the sample's own speed whatever the tempo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioClip {
    pub sample: SampleId,
    /// Seconds into the sample where the clip begins.
    pub offset: f64,
    /// Linear: 1 is unity.
    pub gain: f32,
    /// Seconds.
    pub fade_in: f64,
    pub fade_out: f64,
    /// Semitones, by playing faster or slower.
    pub pitch: f32,
    pub reverse: bool,
}

/// A curve over the song's time that moves one thing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub id: EnvelopeId,
    pub target: EnvTarget,
    /// Sorted by `at`, in beats. Before the first point and after the last the value stays.
    pub points: Vec<Point>,
    pub shown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnvTarget {
    Param(ParamTarget),
    /// The gain of an audio cable: 0 is silence, 0.5 unity, 1 is +12 dB.
    CableGain(CableId),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// Beats in an envelope of the arrangement, rows in a curve of a pattern.
    pub at: f64,
    /// 0 to 1: the parameter's minimum to its maximum.
    pub value: f32,
    /// How the value moves on to the next point.
    pub shape: Shape,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    Line,
    /// Stays, then jumps.
    Hold,
    /// Eases out and in.
    Smooth,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub at: f64,
    pub name: String,
}
