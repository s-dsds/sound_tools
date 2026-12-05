//! Everything the user edits that is not an automatable parameter (the pads and where their keys
//! sit), and how it is saved.
//!
//! Pads are saved by name: each one's trick by [`Kind::key`] and its values by spec key, so the
//! engine can add, drop or reorder tricks and parameters without breaking saved projects.

use glitch_engine::{factory, Bank, Kind, Pad, PADS};
use plugin_kit::Params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Longest pad name, in characters.
pub const MAX_NAME: usize = 24;
/// First pad key unless the user moves them: C2.
pub const DEFAULT_PAD_BASE: u8 = 36;
/// Highest first pad key that keeps every pad on the keyboard.
pub const MAX_PAD_BASE: u8 = (128 - PADS) as u8;

/// A pad and what the user calls it.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedPad {
    pub name: String,
    pub pad: Pad,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub pads: [NamedPad; PADS],
    /// Key of the first pad; the others take the keys above it.
    pub pad_base: u8,
}

impl Default for Document {
    fn default() -> Self {
        Self { pads: std::array::from_fn(factory_pad), pad_base: DEFAULT_PAD_BASE }
    }
}

impl NamedPad {
    /// Makes this pad, in slot `index`, a pad of `kind` with that kind's default values. A name
    /// the user chose stays; a name that only said what the pad was (the factory one, or the old
    /// trick's) follows the new trick.
    pub fn set_kind(&mut self, index: usize, kind: Kind) {
        if self.pad.kind == kind {
            return;
        }
        let name = self.name.trim();
        if name.is_empty() || name == factory_pad(index).name || name == self.pad.kind.name() {
            self.name = kind.name().to_owned();
        }
        self.pad = Pad { chaos: self.pad.chaos, ..Pad::new(kind) };
    }
}

/// Pad `index` as it comes from the factory.
pub fn factory_pad(index: usize) -> NamedPad {
    let (name, pad) = factory()[index.min(PADS - 1)];
    NamedPad { name: name.to_owned(), pad }
}

/// The pad that `key` plays when the pads start at `base`.
pub fn pad_at(base: u8, key: u8) -> Option<usize> {
    let pad = usize::from(key.checked_sub(base)?);
    (pad < PADS).then_some(pad)
}

/// `name` without control characters, at most [`MAX_NAME`] characters long.
pub fn clean_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect()
}

impl Document {
    /// Repairs anything out of range. Call after loading and after edits.
    pub fn sanitize(&mut self) {
        for slot in &mut self.pads {
            if slot.name.chars().count() > MAX_NAME || slot.name.chars().any(char::is_control) {
                slot.name = clean_name(&slot.name);
            }
            slot.pad = slot.pad.sanitized();
        }
        self.pad_base = self.pad_base.min(MAX_PAD_BASE);
    }

    /// The pads as the engine wants them.
    pub fn bank(&self) -> Bank {
        std::array::from_fn(|i| self.pads[i].pad)
    }

    /// The key that plays pad `index`.
    pub fn key_of(&self, index: usize) -> u8 {
        self.pad_base.saturating_add(index.min(PADS - 1) as u8)
    }

    /// What pad `index` is called: its name, or "Pad N" while it has none.
    pub fn label(&self, index: usize) -> String {
        let name = self.pads[index].name.trim();
        if name.is_empty() {
            format!("Pad {}", index + 1)
        } else {
            name.to_owned()
        }
    }

    /// Makes pad `index` a pad of `kind`; see [`NamedPad::set_kind`].
    pub fn set_kind(&mut self, index: usize, kind: Kind) {
        self.pads[index].set_kind(index, kind);
    }

    /// Puts pad `index` back as it came from the factory.
    pub fn reset_pad(&mut self, index: usize) {
        self.pads[index] = factory_pad(index);
    }

    /// Every pad's key and name, in key order, for hosts that label their piano roll.
    pub fn key_names(&self) -> Vec<(u8, String)> {
        (0..PADS).map(|i| (self.key_of(i), self.label(i))).collect()
    }
}

/// The saved form of a pad.
#[derive(Serialize, Deserialize)]
struct SavedPad {
    #[serde(default)]
    name: Option<String>,
    /// [`Kind::key`].
    #[serde(default)]
    kind: String,
    /// By spec key, plain values.
    #[serde(default)]
    values: BTreeMap<String, f64>,
    #[serde(default)]
    chaos: Option<bool>,
}

impl SavedPad {
    fn from(slot: &NamedPad) -> Self {
        let pad = slot.pad;
        let values = pad.kind.specs().iter().zip(pad.values).map(|(spec, v)| (spec.key.to_owned(), f64::from(v))).collect();
        Self { name: Some(slot.name.clone()), kind: pad.kind.key().to_owned(), values, chaos: Some(pad.chaos) }
    }

    /// The pad for slot `index`. An unknown trick gives the factory pad; unknown values are
    /// ignored and missing ones take their defaults.
    fn load(self, index: usize) -> NamedPad {
        let factory = factory_pad(index);
        let Some(kind) = Kind::from_key(&self.kind) else { return factory };
        let mut pad = Pad::new(kind);
        for (key, value) in &self.values {
            pad = pad.with(key, *value as f32);
        }
        pad.chaos = self.chaos.unwrap_or(pad.chaos);
        let name = match self.name {
            Some(name) => clean_name(&name),
            None if kind == factory.pad.kind => factory.name,
            None => kind.name().to_owned(),
        };
        NamedPad { name, pad }
    }
}

/// The saved form of [`Document`].
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct SavedDoc {
    pad_base: u8,
    pads: Vec<SavedPad>,
}

impl Default for SavedDoc {
    fn default() -> Self {
        Self::from(&Document::default())
    }
}

impl From<&Document> for SavedDoc {
    fn from(doc: &Document) -> Self {
        Self { pad_base: doc.pad_base, pads: doc.pads.iter().map(SavedPad::from).collect() }
    }
}

impl From<SavedDoc> for Document {
    /// Pads missing from the saved list are the factory's; extra ones are dropped.
    fn from(saved: SavedDoc) -> Self {
        let mut doc = Document { pad_base: saved.pad_base, ..Document::default() };
        for (index, pad) in saved.pads.into_iter().take(PADS).enumerate() {
            doc.pads[index] = pad.load(index);
        }
        doc.sanitize();
        doc
    }
}

const FORMAT: &str = "dsds.glitch";
const VERSION: u32 = 1;

/// The saved form of a plugin instance.
#[derive(Serialize, Deserialize)]
struct StateFile {
    format: String,
    version: u32,
    /// Parameter values by key, so parameters can be added or reordered later.
    params: BTreeMap<String, f64>,
    doc: SavedDoc,
}

#[derive(Debug)]
pub enum StateError {
    /// Not a state written by this plugin.
    Foreign,
    /// Written by a newer version than this build understands.
    TooNew(u32),
    Corrupt(String),
}

impl std::fmt::Display for StateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Foreign => write!(f, "state does not belong to this plugin"),
            Self::TooNew(v) => write!(f, "state was saved by a newer version (format {v})"),
            Self::Corrupt(e) => write!(f, "state is damaged: {e}"),
        }
    }
}

impl std::error::Error for StateError {}

pub fn save_state(params: &Params, doc: &Document) -> Vec<u8> {
    let file = StateFile {
        format: FORMAT.to_owned(),
        version: VERSION,
        params: params.defs().iter().enumerate().map(|(i, d)| (d.key.to_owned(), params.get(i))).collect(),
        doc: SavedDoc::from(doc),
    };
    serde_json::to_vec(&file).expect("state is plain data and always serializes")
}

/// Parses a saved state. Parameters missing from it keep their defaults.
pub fn load_state(bytes: &[u8]) -> Result<(BTreeMap<String, f64>, Document), StateError> {
    let file: StateFile = serde_json::from_slice(bytes).map_err(|e| StateError::Corrupt(e.to_string()))?;
    if file.format != FORMAT {
        return Err(StateError::Foreign);
    }
    if file.version > VERSION {
        return Err(StateError::TooNew(file.version));
    }
    Ok((file.params, Document::from(file.doc)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{DEFS, SEED};
    use serde_json::json;

    fn state(doc: serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(&json!({ "format": "dsds.glitch", "version": 1, "params": {}, "doc": doc })).unwrap()
    }

    #[test]
    fn the_default_document_is_the_factory_bank_from_c2() {
        let doc = Document::default();
        assert_eq!(doc.bank(), glitch_engine::factory_bank());
        assert_eq!(doc.pad_base, 36);
        assert_eq!(doc.pads[0].name, "Roll 1/8");
        assert_eq!(doc.pads[23].name, "Dub throw");
        assert_eq!((doc.key_of(0), doc.key_of(23)), (36, 59));
        assert_eq!(pad_at(36, 36), Some(0));
        assert_eq!(pad_at(36, 59), Some(23));
        assert_eq!(pad_at(36, 60), None);
        assert_eq!(pad_at(36, 35), None);
        assert_eq!(pad_at(MAX_PAD_BASE, 127), Some(23));
    }

    #[test]
    fn state_round_trips() {
        let params = Params::new(&DEFS);
        params.set(SEED, 42.0);
        let mut doc = Document::default();
        doc.pad_base = 48;
        doc.pads[3].name = "Rush hour".to_owned();
        doc.pads[3].pad = doc.pads[3].pad.with("climb", -2.5).with("gate", 0.33);
        doc.pads[5].pad.chaos = false;
        doc.set_kind(14, Kind::Filter);
        doc.pads[14].pad = doc.pads[14].pad.with("cutoff", 1234.5);
        let bytes = save_state(&params, &doc);
        let (values, loaded) = load_state(&bytes).unwrap();
        assert_eq!(loaded, doc);
        assert_eq!(values["seed"], 42.0);
        assert_eq!(values.len(), DEFS.len());
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["format"], "dsds.glitch");
        assert_eq!(json["doc"]["pads"][14]["kind"], "filter", "tricks are saved by key");
        assert_eq!(json["doc"]["pads"][14]["values"]["cutoff"], 1234.5, "values by spec key");
        assert_eq!(json["doc"]["pads"][14]["name"], "Filter");
        assert_eq!(json["doc"]["pads"][5]["chaos"], false);
    }

    #[test]
    fn rejects_foreign_and_newer_states() {
        assert!(matches!(load_state(b"not json"), Err(StateError::Corrupt(_))));
        assert!(matches!(load_state(br#"{"format":"other","version":1,"params":{},"doc":{}}"#), Err(StateError::Foreign)));
        assert!(matches!(load_state(br#"{"format":"dsds.repeater","version":1,"params":{},"doc":{}}"#), Err(StateError::Foreign)));
        assert!(matches!(
            load_state(br#"{"format":"dsds.glitch","version":2,"params":{},"doc":{}}"#),
            Err(StateError::TooNew(2))
        ));
        let (_, doc) = load_state(&state(json!({}))).unwrap();
        assert_eq!(doc, Document::default(), "missing fields fall back to defaults");
    }

    #[test]
    fn unknown_tricks_and_values_fall_back_and_everything_is_repaired() {
        let long = "x".repeat(40);
        let (_, doc) = load_state(&state(json!({
            "pad_base": 200,
            "pads": [
                { "name": "From the future", "kind": "granulator", "values": { "grains": 7 } },
                { "name": "Fast", "kind": "tape", "values": { "rate": 15, "warp": 3, "decay": 9 }, "chaos": false },
                { "kind": "crush", "values": {} },
                { "name": long, "kind": "ring", "values": { "freq": -5, "depth": 0.5 } },
                { "name": "Tab\tbed", "kind": "gate" },
            ],
        })))
        .unwrap();
        assert_eq!(doc.pad_base, MAX_PAD_BASE);
        assert_eq!(doc.pads[0], factory_pad(0), "an unknown trick is the factory pad");
        let fast = doc.pads[1].pad;
        assert_eq!((fast.kind, fast.chaos), (Kind::Tape, false));
        assert_eq!(fast.get("rate"), 15.0);
        assert_eq!(fast.get("decay"), 1.0, "clamped");
        assert_eq!(fast.get("speed"), 1.0, "missing values take their defaults");
        assert_eq!(doc.pads[1].name, "Fast");
        assert_eq!(doc.pads[2].name, "Crush", "no name: what the trick is");
        assert_eq!(doc.pads[2].pad, Pad::new(Kind::Crush));
        assert_eq!(doc.pads[3].name.chars().count(), MAX_NAME);
        assert_eq!(doc.pads[3].pad.get("freq"), 20.0);
        assert_eq!(doc.pads[3].pad.get("depth"), 0.5);
        assert_eq!(doc.pads[4].name, "Tabbed");
        assert_eq!(doc.pads[5..], Document::default().pads[5..], "missing pads are the factory's");
        // A name-less pad of the factory's trick keeps the factory name.
        let (_, doc) = load_state(&state(json!({ "pads": [{ "kind": "tape" }] }))).unwrap();
        assert_eq!(doc.pads[0].name, "Roll 1/8");
    }

    #[test]
    fn changing_the_trick_resets_the_values_and_keeps_names_the_user_chose() {
        let mut doc = Document::default();
        doc.pads[14].pad.chaos = false;
        doc.set_kind(14, Kind::Delay);
        assert_eq!(doc.pads[14].name, "Delay", "the factory name followed the trick");
        assert_eq!(doc.pads[14].pad, Pad { chaos: false, ..Pad::new(Kind::Delay) });
        doc.set_kind(14, Kind::Pan);
        assert_eq!(doc.pads[14].name, "Pan", "and so does the old trick's name");
        doc.pads[14].name = "My pan".to_owned();
        doc.set_kind(14, Kind::Gate);
        assert_eq!(doc.pads[14].name, "My pan");
        assert_eq!(doc.pads[14].pad.kind, Kind::Gate);
        let before = doc.pads[14].clone();
        doc.set_kind(14, Kind::Gate);
        assert_eq!(doc.pads[14], before, "the same trick changes nothing");
        doc.reset_pad(14);
        assert_eq!(doc.pads[14], factory_pad(14));
    }

    #[test]
    fn key_names_follow_the_pads() {
        let mut doc = Document::default();
        let names = doc.key_names();
        assert_eq!(names.len(), PADS);
        assert_eq!(names[0], (36, "Roll 1/8".to_owned()));
        assert_eq!(names[14], (50, "Crush".to_owned()));
        doc.pad_base = 60;
        doc.pads[2].name = "  ".to_owned();
        let names = doc.key_names();
        assert_eq!(names[0].0, 60);
        assert_eq!(names[2], (62, "Pad 3".to_owned()), "a blank name reads as the pad's number");
        assert!(names.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(clean_name("a\nb\u{7f}c"), "abc");
    }
}
