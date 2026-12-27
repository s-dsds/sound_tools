//! Why an edit was refused. The song is then as it was before.

use crate::{CableId, ClipId, EnvelopeId, LaneId, MachineId, NotationError, PatternId, SampleId};
use std::fmt;

pub type Edit<T = ()> = Result<T, EditError>;

#[derive(Clone, Debug, PartialEq)]
pub enum EditError {
    NoMachine(MachineId),
    NoCable(CableId),
    NoPattern(PatternId),
    NoLane(LaneId),
    NoClip(ClipId),
    NoEnvelope(EnvelopeId),
    NoSample(SampleId),
    NoInstrument(u8),
    /// By index, from 0.
    NoMarker(usize),
    NoPoint(usize),
    NoTrack(usize),
    NoColumn { track: usize, column: usize },
    NoRow { row: u32, rows: u32 },
    NoPort { machine: String, side: PortSide, port: u16, there: Vec<String> },
    NoParam { machine: String, param: u32 },
    /// There is one master, always.
    MasterStays,
    /// Only `add_plugin` makes a plugin's machine: it needs the ports and parameters.
    NeedsPlugin,
    AlreadyConnected(CableId),
    /// The machines on the way round, the first one again at the end.
    Loop(Vec<String>),
    /// The cable is of another kind than the rule: "audio", "notes" or "control".
    WrongCable { cable: CableId, wanted: &'static str },
    InstrumentTaken { number: u8, name: String },
    NoFreeInstrument,
    /// The machine has no note input, so that no instrument can play it.
    TakesNoNotes(String),
    /// A note cell for a parameter column or the other way round.
    WrongColumn { track: usize, column: usize, wanted: &'static str },
    /// The highest or lowest key of the block would leave the range of C-0 to B-9.
    KeyOutOfRange { track: usize, column: usize, row: u32 },
    /// A lane with audio clips plays them through this tape machine.
    TapeInUse { lane: String },
    SampleInUse { name: String, clips: usize },
    /// A pattern clip can only begin on a row.
    BetweenRows { nearest: f64 },
    BadValue(String),
    Notation(NotationError),
}

/// Which list of a machine's ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortSide {
    AudioIn,
    AudioOut,
    NoteIn,
    NoteOut,
}

impl fmt::Display for PortSide {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            PortSide::AudioIn => "audio input",
            PortSide::AudioOut => "audio output",
            PortSide::NoteIn => "note input",
            PortSide::NoteOut => "note output",
        })
    }
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NoMachine(id) => write!(f, "there is no machine with id {}", id.0),
            Self::NoCable(id) => write!(f, "there is no cable with id {}", id.0),
            Self::NoPattern(id) => write!(f, "there is no pattern with id {}", id.0),
            Self::NoLane(id) => write!(f, "there is no lane with id {}", id.0),
            Self::NoClip(id) => write!(f, "there is no clip with id {}", id.0),
            Self::NoEnvelope(id) => write!(f, "there is no envelope with id {}", id.0),
            Self::NoSample(id) => write!(f, "there is no sample with id {}", id.0),
            Self::NoInstrument(number) => write!(f, "there is no instrument {number:02X}"),
            Self::NoMarker(index) => write!(f, "there is no marker {index} (counted from 0)"),
            Self::NoPoint(index) => write!(f, "there is no point {index} (counted from 0)"),
            Self::NoTrack(track) => write!(f, "the pattern has no track {track} (counted from 0)"),
            Self::NoColumn { track, column } => {
                write!(f, "track {track} of the pattern has no column {column} (counted from 0)")
            }
            Self::NoRow { row, rows } => write!(f, "row {row} is outside the pattern, which has {rows} rows"),
            Self::NoPort { machine, side, port, there } if there.is_empty() => {
                write!(f, "\"{machine}\" has no {side} {port}: it has no {side}s")
            }
            Self::NoPort { machine, side, port, there } => {
                write!(f, "\"{machine}\" has no {side} {port}; it has")?;
                there.iter().enumerate().try_for_each(|(i, name)| write!(f, "{} {i} \"{name}\"", if i > 0 { "," } else { "" }))
            }
            Self::NoParam { machine, param } => write!(f, "\"{machine}\" has no parameter with id {param}"),
            Self::MasterStays => f.write_str("the master cannot be removed, and a song has only one"),
            Self::NeedsPlugin => f.write_str("a plugin is added with its ports and parameters, not as a built-in machine"),
            Self::AlreadyConnected(id) => write!(f, "these two are connected already, by cable {}", id.0),
            Self::Loop(names) => write!(f, "that would close a loop: {}", names.join(" -> ")),
            Self::WrongCable { cable, wanted } => write!(f, "cable {} does not carry {wanted}", cable.0),
            Self::InstrumentTaken { number, name } => write!(f, "instrument {number:02X} is taken by \"{name}\""),
            Self::NoFreeInstrument => f.write_str("all 255 instrument numbers are taken"),
            Self::TakesNoNotes(name) => write!(f, "\"{name}\" has no note input, so it cannot be an instrument"),
            Self::WrongColumn { track, column, wanted } => {
                write!(f, "column {column} of track {track} does not hold {wanted}")
            }
            Self::KeyOutOfRange { track, column, row } => {
                write!(f, "the note in row {row}, track {track}, column {column} would leave the range C-0 to B-9")
            }
            Self::TapeInUse { lane } => {
                write!(f, "lane \"{lane}\" plays its audio clips through this machine; remove or move the clips first")
            }
            Self::SampleInUse { name, clips } => write!(f, "sample \"{name}\" is used by {clips} clip(s)"),
            Self::BetweenRows { nearest } => {
                write!(f, "a pattern clip can only begin on a row; the nearest is at beat {nearest}")
            }
            Self::BadValue(why) => f.write_str(why),
            Self::Notation(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for EditError {}

impl From<NotationError> for EditError {
    fn from(error: NotationError) -> Self {
        Self::Notation(error)
    }
}

/// Refuses what no part of a song can hold: the song file has no word for these numbers either.
pub(crate) fn finite(value: f64, what: &str) -> Edit<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(EditError::BadValue(format!("{what} must be a number, not {value}")))
    }
}

/// As [`finite`], and not below zero.
pub(crate) fn not_negative(value: f64, what: &str) -> Edit<f64> {
    if finite(value, what)? < 0.0 {
        return Err(EditError::BadValue(format!("{what} cannot be negative ({value})")));
    }
    Ok(value)
}

/// So that `?` works where an edit's refusal becomes a line of text for the user.
impl From<EditError> for String {
    fn from(error: EditError) -> Self {
        error.to_string()
    }
}
