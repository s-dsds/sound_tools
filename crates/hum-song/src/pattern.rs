//! A pattern: rows of cells, in tracks.

use crate::serial::PatternFile;
use crate::{MachineId, PatternId, Point};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "PatternFile", into = "PatternFile")]
pub struct Pattern {
    pub id: PatternId,
    pub name: String,
    pub rows: u32,
    /// Rows in a beat. 0 takes the song's.
    pub lpb: u8,
    /// Side by side in the editor. They may belong to any machines: one pattern can hold a whole section of the
    /// song, or the part of a single machine.
    pub tracks: Vec<Track>,
    /// Curves drawn over the pattern; they play wherever the pattern plays. `Point::at` counts rows.
    pub curves: Vec<Curve>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub name: String,
    /// The instrument of notes that name none. 0: none.
    pub instrument: u8,
    pub muted: bool,
    /// Drawn narrow, cells hidden.
    pub collapsed: bool,
    pub columns: Vec<Column>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Notes(NoteColumn),
    Param(ParamColumn),
}

/// One voice of a track: a note that starts ends the note before it in the same column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoteColumn {
    /// One for each row of the pattern.
    pub cells: Vec<NoteCell>,
    pub shown: Shown,
}

/// Which parts of a note column the editor shows. Hidden parts still play.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shown {
    pub instrument: bool,
    pub volume: bool,
    pub pan: bool,
    pub delay: bool,
    /// 0 to 2.
    pub effects: u8,
}

impl Default for Shown {
    fn default() -> Self {
        Self { instrument: true, volume: true, pan: false, delay: false, effects: 1 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Note {
    #[default]
    Empty,
    /// A MIDI key, 0 to 119. Shown as C-0 to B-9, so C-5 is middle C (key 60) as on the classic trackers.
    Key(u8),
    /// Releases the note: `===`.
    Off,
    /// Stops it at once: `^^^`.
    Cut,
    /// Lets it fade out: `~~~`.
    Fade,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteCell {
    pub note: Note,
    /// 1 to 255, a number of the song's instrument list. 0: none given.
    pub instrument: u8,
    /// 0 to 0x7F. With a note it is its velocity, alone it changes the level of the sounding note.
    pub volume: Option<u8>,
    /// 0 left, 0x40 middle, 0x80 right.
    pub pan: Option<u8>,
    /// How late in the row, in 256ths of it.
    pub delay: u8,
    pub fx: [Fx; 2],
}

impl NoteCell {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// An effect command: a letter and a value, as on the classic trackers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fx {
    /// An ASCII letter or digit. 0: none.
    pub command: u8,
    pub value: u8,
}

/// A parameter of a machine. A knob of a macro is one too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ParamTarget {
    pub machine: MachineId,
    pub param: u32,
}

/// A column of values for one parameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParamColumn {
    pub target: ParamTarget,
    /// One for each row of the pattern.
    pub cells: Vec<ParamCell>,
    /// Hex digits shown and typed: 2 or 4.
    pub digits: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParamCell {
    /// 0 is the parameter's minimum, 0xFFFF its maximum.
    pub value: Option<u16>,
    /// Moves in a straight line to the next value below instead of jumping there.
    pub glide: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub target: ParamTarget,
    pub points: Vec<Point>,
}
