//! What a plugin says about itself.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// What a plugin is for, from its features and nothing else: an effect with a note port is still an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Instrument,
    Effect,
    NoteEffect,
    Other,
}

impl Kind {
    pub fn from_features<S: AsRef<str>>(features: &[S]) -> Self {
        let has = |name: &str| features.iter().any(|feature| feature.as_ref() == name);
        if has("instrument") {
            Kind::Instrument
        } else if has("audio-effect") {
            Kind::Effect
        } else if has("note-effect") {
            Kind::NoteEffect
        } else {
            Kind::Other
        }
    }
}

/// A plugin in a file. One file may hold several.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub path: PathBuf,
    /// Never changes; what a project should save.
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub description: String,
    pub features: Vec<String>,
    pub kind: Kind,
}

/// What plugins are told about the application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub vendor: String,
    pub url: String,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioPort {
    /// Stays the same when ports come and go; what a project should save.
    pub id: u32,
    pub name: String,
    pub channels: usize,
    pub main: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteDialect {
    /// Notes with ids, and note expressions.
    Clap,
    Midi,
    MidiMpe,
    Midi2,
}

/// Any port takes the note events of this crate; for one that only knows MIDI they are translated. Raw MIDI
/// messages are only for ports that support a MIDI dialect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotePort {
    pub id: u32,
    pub name: String,
    pub dialects: Vec<NoteDialect>,
    pub preferred: Option<NoteDialect>,
}

impl NotePort {
    pub fn supports(&self, dialect: NoteDialect) -> bool {
        self.dialects.contains(&dialect)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParamFlags {
    pub automatable: bool,
    pub modulatable: bool,
    /// Whole numbers only: values must not glide.
    pub stepped: bool,
    /// Stepped, and each value has a name.
    pub choice: bool,
    /// Wraps around at its ends, like a phase.
    pub periodic: bool,
    /// Not to be shown at the moment. May change while the plugin runs.
    pub hidden: bool,
    pub read_only: bool,
    /// The switch that takes the plugin out of the signal.
    pub bypass: bool,
    /// Changes are only heard with the next block.
    pub requires_process: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParamInfo {
    /// Never changes; names and places in the list do.
    pub id: u32,
    pub name: String,
    /// Where it belongs, with `/` between levels. Empty if nowhere in particular.
    pub module: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub flags: ParamFlags,
}

/// The name of one or more keys. `None` stands for every port, channel or key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteName {
    pub name: String,
    pub port: Option<u16>,
    pub channel: Option<u16>,
    pub key: Option<u16>,
}

impl NoteName {
    /// The name that fits a note best: the most specific one of those that match.
    pub fn find(names: &[NoteName], port: u16, channel: u16, key: u16) -> Option<&NoteName> {
        let fits = |own: Option<u16>, wanted| own.is_none_or(|own| own == wanted);
        names
            .iter()
            .filter(|n| fits(n.port, port) && fits(n.channel, channel) && fits(n.key, key) && !n.name.is_empty())
            .max_by_key(|n| [n.port, n.channel, n.key].iter().flatten().count())
    }
}

/// One of the sounds a plugin offers: a preset, a kit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sound {
    pub name: String,
    /// The heading it stands under in the plugin's own list, or empty.
    pub group: String,
    /// The user's own, not one that came with the plugin.
    pub user: bool,
}

/// How long a plugin sounds on after its input has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tail {
    Frames(u32),
    Endless,
}

/// Physical pixels on X11.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorSize {
    pub width: u32,
    pub height: u32,
}
