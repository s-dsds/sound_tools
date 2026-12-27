//! How the parts of a song are written in its file, where that differs from how they are held.

use crate::{base64, Blob, Column, Curve, NoteColumn, Param, ParamColumn, ParamTarget, Pattern, PatternId, Shown, Track};
use crate::{TextForm, MAX_ROWS};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Fields with their usual value are left out of the file.
pub(crate) fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

pub(crate) fn one_f32() -> f32 {
    1.0
}

pub(crate) fn yes() -> bool {
    true
}


/// Reads a parameter in which only the id has to be there.
#[derive(Deserialize)]
pub(crate) struct ParamFile {
    id: u32,
    name: Option<String>,
    #[serde(default)]
    module: String,
    min: Option<f64>,
    max: Option<f64>,
    default: Option<f64>,
    value: Option<f64>,
    #[serde(default)]
    stepped: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(default = "yes")]
    automatable: bool,
}

impl From<ParamFile> for Param {
    fn from(file: ParamFile) -> Self {
        let min = file.min.unwrap_or(0.0);
        let default = file.default.or(file.value).unwrap_or(min);
        Param {
            id: file.id,
            name: file.name.unwrap_or_else(|| format!("Parameter {}", file.id)),
            module: file.module,
            min,
            max: file.max.unwrap_or(1.0),
            default,
            value: file.value.unwrap_or(default),
            stepped: file.stepped,
            hidden: file.hidden,
            automatable: file.automatable,
        }
    }
}

/// One text or a list of them. A person may write either; a list has a line of the file for each.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Lines {
    One(String),
    Many(Vec<String>),
}

impl Lines {
    /// The lines of a text, so that a change of one of them is a change of one line in the file.
    fn split(text: &str) -> Self {
        if text.contains('\n') {
            Lines::Many(text.split('\n').map(str::to_owned).collect())
        } else {
            Lines::One(text.to_owned())
        }
    }

    fn join(self, between: &str) -> String {
        match self {
            Lines::One(text) => text,
            Lines::Many(lines) => lines.join(between),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum BlobFile {
    Text(Lines),
    Base64(Lines),
}

impl Serialize for Blob {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        /// Letters of base64 in a line of the file.
        const WIDTH: usize = 96;
        let file = match self {
            Blob::Text(text) => BlobFile::Text(Lines::split(text)),
            Blob::Bytes(bytes) if bytes.len() <= WIDTH / 4 * 3 => BlobFile::Base64(Lines::One(base64::encode(bytes))),
            Blob::Bytes(bytes) => BlobFile::Base64(Lines::Many(bytes.chunks(WIDTH / 4 * 3).map(base64::encode).collect())),
        };
        file.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Blob {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match BlobFile::deserialize(deserializer)? {
            BlobFile::Text(lines) => Blob::Text(lines.join("\n")),
            BlobFile::Base64(lines) => Blob::Bytes(base64::decode(&lines.join("")).map_err(D::Error::custom)?),
        })
    }
}

/// A pattern in the file: what its columns are, and then all cells as lines of the notation.
#[derive(Serialize, Deserialize)]
pub(crate) struct PatternFile {
    id: PatternId,
    #[serde(default)]
    name: String,
    rows: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    lpb: u8,
    #[serde(default)]
    tracks: Vec<TrackFile>,
    #[serde(default, skip_serializing_if = "is_default")]
    curves: Vec<Curve>,
    #[serde(default = "no_cells")]
    cells: Lines,
}

fn no_cells() -> Lines {
    Lines::Many(Vec::new())
}

#[derive(Serialize, Deserialize)]
struct TrackFile {
    #[serde(default)]
    name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    instrument: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    muted: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    collapsed: bool,
    #[serde(default)]
    columns: Vec<ColumnFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ColumnFile {
    Notes {
        #[serde(default, skip_serializing_if = "is_default")]
        shown: Shown,
    },
    Param {
        machine: crate::MachineId,
        param: u32,
        #[serde(default = "two")]
        digits: u8,
    },
}

fn two() -> u8 {
    2
}

impl From<Pattern> for PatternFile {
    fn from(pattern: Pattern) -> Self {
        let cells = Lines::Many(pattern.to_text(TextForm::Sparse).lines().map(str::to_owned).collect());
        let column = |column: &Column| match column {
            Column::Notes(notes) => ColumnFile::Notes { shown: notes.shown },
            Column::Param(ParamColumn { target, digits, .. }) => {
                ColumnFile::Param { machine: target.machine, param: target.param, digits: *digits }
            }
        };
        let track = |track: Track| TrackFile {
            columns: track.columns.iter().map(column).collect(),
            name: track.name,
            instrument: track.instrument,
            muted: track.muted,
            collapsed: track.collapsed,
        };
        Self {
            id: pattern.id,
            name: pattern.name,
            rows: pattern.rows,
            lpb: pattern.lpb,
            tracks: pattern.tracks.into_iter().map(track).collect(),
            curves: pattern.curves,
            cells,
        }
    }
}

impl TryFrom<PatternFile> for Pattern {
    type Error = String;

    fn try_from(file: PatternFile) -> Result<Self, String> {
        let which = format!("pattern {} \"{}\"", file.id.0, file.name);
        // Before any cell is made: a wrong number here must not fill the memory.
        if !(1..=MAX_ROWS).contains(&file.rows) {
            return Err(format!("{which}: {} rows; a pattern has 1 to {MAX_ROWS}", file.rows));
        }
        let rows = file.rows as usize;
        let column = |column| match column {
            ColumnFile::Notes { shown } => Column::Notes(NoteColumn { cells: vec![Default::default(); rows], shown }),
            ColumnFile::Param { machine, param, digits } => {
                let target = ParamTarget { machine, param };
                Column::Param(ParamColumn { target, cells: vec![Default::default(); rows], digits })
            }
        };
        let track = |track: TrackFile| Track {
            name: track.name,
            instrument: track.instrument,
            muted: track.muted,
            collapsed: track.collapsed,
            columns: track.columns.into_iter().map(column).collect(),
        };
        let mut pattern = Pattern {
            id: file.id,
            name: file.name,
            rows: file.rows,
            lpb: file.lpb,
            tracks: file.tracks.into_iter().map(track).collect(),
            curves: file.curves,
        };
        pattern.set_text(&file.cells.join("\n")).map_err(|error| format!("{which}, cells: {error}"))?;
        Ok(pattern)
    }
}
