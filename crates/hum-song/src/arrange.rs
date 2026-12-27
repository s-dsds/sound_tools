//! The arrangement: lanes of clips and envelopes over the song's time.

use crate::serial::{is_default, one_f32, yes};
use crate::{CableId, ClipId, EnvelopeId, LaneId, MachineId, ParamTarget, PatternId, SampleId};
use serde::{Deserialize, Serialize};

/// One row of the horizontal timeline, one column of the tracker's sequence view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    pub id: LaneId,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub muted: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub solo: bool,
    /// The tape machine that plays this lane's audio clips. A lane of patterns only has none.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tape: Option<MachineId>,
    /// In any order; they may overlap.
    #[serde(default)]
    pub clips: Vec<Clip>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub envelopes: Vec<Envelope>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ClipId,
    /// Beats from the start of the song.
    #[serde(default)]
    pub start: f64,
    /// Beats.
    pub length: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub muted: bool,
    pub content: ClipContent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipContent {
    /// Plays the pattern from `first_row`, and again from its top for as long as the clip lasts.
    Pattern {
        pattern: PatternId,
        #[serde(default, skip_serializing_if = "is_default")]
        first_row: u32,
    },
    Audio(AudioClip),
}

/// A piece of a sample of the pool on the timeline. It plays at the sample's own speed whatever the tempo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioClip {
    pub sample: SampleId,
    /// Seconds into the sample where the clip begins.
    #[serde(default)]
    pub offset: f64,
    /// Linear: 1 is unity.
    #[serde(default = "one_f32")]
    pub gain: f32,
    /// Seconds.
    #[serde(default, skip_serializing_if = "is_default")]
    pub fade_in: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub fade_out: f64,
    /// Semitones, by playing faster or slower.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pitch: f32,
    #[serde(default, skip_serializing_if = "is_default")]
    pub reverse: bool,
}

/// A curve over the song's time that moves one thing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub id: EnvelopeId,
    pub target: EnvTarget,
    /// Sorted by `at`, in beats. Before the first point and after the last the value stays.
    #[serde(default)]
    pub points: Vec<Point>,
    #[serde(default = "yes")]
    pub shown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    #[serde(default, skip_serializing_if = "is_default")]
    pub shape: Shape,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    #[serde(default)]
    pub name: String,
}
