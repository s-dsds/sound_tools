//! A machine: one box of the machine view.

use crate::serial::{is_default, ParamFile};
use crate::MachineId;
use serde::{Deserialize, Serialize};

/// Parameter of the master: its level, 0 to 1 (1 is unity).
pub const MASTER_VOLUME: u32 = 0;
/// Parameter of the master: the tempo in quarter notes per minute. Patterns and envelopes change the tempo through it.
pub const MASTER_TEMPO: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub id: MachineId,
    /// Shown on the box. Free text; machines are told apart by `id`.
    #[serde(default)]
    pub name: String,
    pub kind: MachineKind,
    /// Where the box is in the machine view, in text cells.
    #[serde(default)]
    pub place: (i32, i32),
    /// Silent, but still running.
    #[serde(default, skip_serializing_if = "is_default")]
    pub muted: bool,
    /// An effect that passes its input through untouched.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bypassed: bool,
    /// Heard alone: only sound that passes through a machine with this gets to the master. See
    /// [`Song::cut_by_solo`](crate::Song::cut_by_solo).
    #[serde(default, skip_serializing_if = "is_default")]
    pub solo: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub ports: Ports,
    /// What it offers, with the values it had last. Kept in the song so that a song can be read, edited and drawn
    /// without loading its plugins, and so that a missing plugin loses nothing.
    #[serde(default, skip_serializing_if = "is_default")]
    pub params: Vec<Param>,
    /// What a plugin gave when asked for its state. Taken when the song is saved and before a machine is removed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub state: Option<Blob>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MachineKind {
    /// The way out. There is exactly one. Its parameters are [`MASTER_VOLUME`] and [`MASTER_TEMPO`].
    Master,
    /// A generator or an effect: always a plugin, never built in.
    Plugin(PluginRef),
    /// Plays the audio clips of the lanes that name it.
    Tape,
    /// Knobs that do nothing by themselves: its parameters are the knobs, and control cables carry them on.
    Macro,
    /// Passes notes on. The rules are on the cables that leave it.
    NoteHub,
    /// Notes and controllers from outside.
    MidiIn(MidiSource),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginRef {
    /// "clap" for now.
    #[serde(default = "clap")]
    pub format: String,
    /// The plugin's own id, by which it is found again.
    pub id: String,
    /// Its name when it was added, to show when it is missing.
    #[serde(default)]
    pub name: String,
    /// The file it came from, as a hint only: it decides between several files with this plugin, and is never used if it
    /// is not where the user keeps plugins.
    #[serde(default)]
    pub path: String,
}

fn clap() -> String {
    "clap".to_owned()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MidiSource {
    /// Every device.
    All,
    /// One device, by its name.
    Device(String),
}

/// The names of a machine's ports. Every audio port is stereo for the engine; a mono port is spread or summed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ports {
    #[serde(skip_serializing_if = "is_default")]
    pub audio_in: Vec<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub audio_out: Vec<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub note_in: Vec<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub note_out: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "ParamFile")]
pub struct Param {
    /// The plugin's id for it; the knob number on a macro.
    pub id: u32,
    pub name: String,
    /// Its group, with "/" between levels. May be empty.
    #[serde(skip_serializing_if = "is_default")]
    pub module: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    /// Plain, between `min` and `max`.
    pub value: f64,
    /// Whole numbers only.
    #[serde(skip_serializing_if = "is_default")]
    pub stepped: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub hidden: bool,
    #[serde(skip_serializing_if = "Clone::clone")]
    pub automatable: bool,
}

impl Param {
    /// 0 at `min`, 1 at `max`.
    pub fn normalized(&self, plain: f64) -> f64 {
        if self.max > self.min {
            ((plain - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn plain(&self, normalized: f64) -> f64 {
        let plain = self.min + normalized.clamp(0.0, 1.0) * (self.max - self.min);
        if self.stepped {
            plain.round()
        } else {
            plain
        }
    }
}

/// A plugin's state. Text stays readable in the song file; anything else is kept as bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blob {
    Text(String),
    Bytes(Vec<u8>),
}

impl Blob {
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        match String::from_utf8(bytes) {
            Ok(text) => Blob::Text(text),
            Err(not_text) => Blob::Bytes(not_text.into_bytes()),
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Blob::Text(text) => text.as_bytes(),
            Blob::Bytes(bytes) => bytes,
        }
    }
}
