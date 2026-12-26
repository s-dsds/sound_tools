//! The saved form of the [`Document`], and state and kit files.
//!
//! Reading is lenient below the file's format and version: a value of the wrong type is taken
//! as missing (its default), a number out of range is brought into range, and a list entry that
//! cannot be read is skipped, so one damaged value never costs the whole project.

use super::{clean_name, Document, LayerDoc, PadDoc, SourceDoc, View};
use drum_synth::{Model, Sound};
use pads_engine::{RoomKind, LAYERS, LAYER_SPECS, PADS, PAD_SPECS};
use plugin_kit::Params;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Field readers that take what they can from any JSON value.
mod lenient {
    use super::*;

    fn number(value: &Value) -> Option<f64> {
        value.as_f64().filter(|n| n.is_finite())
    }

    /// A whole number in `0..=max`, rounded and clamped; None for anything but a number.
    fn whole(value: &Value, max: u64) -> Option<u64> {
        number(value).map(|n| n.round().clamp(0.0, max as f64) as u64)
    }

    pub fn u8<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
        Ok(whole(&Value::deserialize(d)?, u64::from(u8::MAX)).unwrap_or(0) as u8)
    }

    pub fn opt_u8<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
        Ok(whole(&Value::deserialize(d)?, u64::from(u8::MAX)).map(|n| n as u8))
    }

    pub fn u32<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
        Ok(whole(&Value::deserialize(d)?, u64::from(u32::MAX)).unwrap_or(0) as u32)
    }

    pub fn opt_u32<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
        Ok(whole(&Value::deserialize(d)?, u64::from(u32::MAX)).map(|n| n as u32))
    }

    pub fn index<'de, D: Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
        Ok(whole(&Value::deserialize(d)?, u64::from(u32::MAX)).unwrap_or(0) as usize)
    }

    pub fn opt_index<'de, D: Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
        Ok(whole(&Value::deserialize(d)?, u64::from(u32::MAX)).map(|n| n as usize))
    }

    pub fn bool<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
        Ok(Value::deserialize(d)?.as_bool().unwrap_or(false))
    }

    pub fn string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        Ok(Value::deserialize(d)?.as_str().map(str::to_owned).unwrap_or_default())
    }

    pub fn opt_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
        Ok(Value::deserialize(d)?.as_str().map(str::to_owned))
    }

    /// Numbers by key; entries that are not numbers are left out.
    pub fn values<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, f32>, D::Error> {
        let Value::Object(map) = Value::deserialize(d)? else { return Ok(BTreeMap::new()) };
        Ok(map.into_iter().filter_map(|(k, v)| Some((k, number(&v)? as f32)).filter(|(_, v)| v.is_finite())).collect())
    }

    pub fn values64<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, f64>, D::Error> {
        let Value::Object(map) = Value::deserialize(d)? else { return Ok(BTreeMap::new()) };
        Ok(map.into_iter().filter_map(|(k, v)| Some((k, number(&v)?))).collect())
    }

    /// A part of the document; its default when it is not one at all.
    pub fn part<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
        Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
    }

    pub fn opt_part<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Option<T>, D::Error> {
        Ok(serde_json::from_value(Value::deserialize(d)?).ok())
    }

    /// The entries that can be read; none when it is not a list.
    pub fn list<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
        let Value::Array(items) = Value::deserialize(d)? else { return Ok(Vec::new()) };
        Ok(items.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
    }

    pub fn opt_list<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Option<Vec<T>>, D::Error> {
        let Value::Array(items) = Value::deserialize(d)? else { return Ok(None) };
        Ok(Some(items.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()))
    }
}

fn by_key<const N: usize>(specs: &[pads_engine::Spec; N], values: &[f32; N]) -> BTreeMap<String, f32> {
    specs.iter().zip(values).map(|(s, v)| (s.key.to_owned(), *v)).collect()
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedSynth {
    /// [`Model::key`].
    #[serde(deserialize_with = "lenient::string")]
    model: String,
    /// By the model's spec keys.
    #[serde(deserialize_with = "lenient::values")]
    values: BTreeMap<String, f32>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedSample {
    /// Absolute.
    #[serde(deserialize_with = "lenient::string")]
    path: String,
    #[serde(deserialize_with = "lenient::u32")]
    start: u32,
    /// Absent: to the end of the file.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_u32")]
    end: Option<u32>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedLayer {
    /// Absent: the first free slot.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_index")]
    slot: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_part")]
    synth: Option<SavedSynth>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_part")]
    sample: Option<SavedSample>,
    #[serde(deserialize_with = "lenient::values")]
    values: BTreeMap<String, f32>,
    #[serde(deserialize_with = "lenient::bool")]
    mute: bool,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedPad {
    /// Pads without an index are ignored.
    #[serde(deserialize_with = "lenient::opt_index")]
    index: Option<usize>,
    #[serde(deserialize_with = "lenient::string")]
    name: String,
    #[serde(deserialize_with = "lenient::u8")]
    color: u8,
    #[serde(deserialize_with = "lenient::values")]
    values: BTreeMap<String, f32>,
    #[serde(deserialize_with = "lenient::list")]
    layers: Vec<SavedLayer>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedView {
    #[serde(deserialize_with = "lenient::index")]
    selected_pad: usize,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_string")]
    browser_dir: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not", deserialize_with = "lenient::bool")]
    follow_keys: bool,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_string")]
    sample_dir: Option<String>,
}

/// The saved form of [`Document`]. In the `pads` list, missing pads are empty. Every version writes
/// the list; where there is none it was left out by hand, or damaged, when the one kit there was to
/// mean was the drum machine, so that is what it still means. A missing `room` is the first one.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedDoc {
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_string")]
    kit_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_u8")]
    base_key: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_part")]
    view: Option<SavedView>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_list")]
    pads: Option<Vec<SavedPad>>,
    /// [`RoomKind::key`].
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "lenient::opt_string")]
    room: Option<String>,
}

/// Paths are saved as text; a path that is not valid Unicode is saved with its odd characters
/// replaced (and will not be found again).
fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl SavedLayer {
    fn from(slot: usize, layer: &LayerDoc) -> Self {
        let (synth, sample) = match &layer.source {
            SourceDoc::Synth(sound) => {
                let values = sound.model.specs().iter().zip(sound.values).map(|(s, v)| (s.key.to_owned(), v)).collect();
                (Some(SavedSynth { model: sound.model.key().to_owned(), values }), None)
            }
            SourceDoc::Sample { path, start, end } => {
                let end = (*end != u32::MAX).then_some(*end);
                (None, Some(SavedSample { path: path_text(path), start: *start, end }))
            }
        };
        Self { slot: Some(slot), synth, sample, values: by_key(&LAYER_SPECS, &layer.values), mute: layer.mute }
    }

    /// None for a source this build does not know (an unknown model, or none at all).
    fn load(self) -> Option<(Option<usize>, LayerDoc)> {
        let source = match (self.synth, self.sample) {
            (Some(synth), _) => {
                let model = Model::from_key(&synth.model)?;
                let sound = synth.values.iter().fold(Sound::new(model), |sound, (k, v)| sound.with(k, *v));
                SourceDoc::Synth(sound)
            }
            (None, Some(sample)) if !sample.path.is_empty() => {
                SourceDoc::Sample { path: PathBuf::from(sample.path), start: sample.start, end: sample.end.unwrap_or(u32::MAX) }
            }
            _ => return None,
        };
        let mut layer = LayerDoc::new(source);
        for (key, value) in &self.values {
            layer.set(key, *value);
        }
        layer.mute = self.mute;
        Some((self.slot, layer))
    }
}

impl SavedPad {
    fn from(index: usize, pad: &PadDoc) -> Self {
        Self {
            index: Some(index),
            name: pad.name.clone(),
            color: pad.color,
            values: by_key(&PAD_SPECS, &pad.values),
            layers: pad.layers.iter().enumerate().filter_map(|(i, l)| Some(SavedLayer::from(i, l.as_ref()?))).collect(),
        }
    }

    fn load(self) -> PadDoc {
        let mut pad = PadDoc::new();
        pad.name = clean_name(&self.name);
        pad.color = self.color;
        for (key, value) in &self.values {
            pad.set(key, *value);
        }
        let mut unplaced = Vec::new();
        for (slot, layer) in self.layers.into_iter().filter_map(SavedLayer::load) {
            match slot.filter(|&s| s < LAYERS && pad.layers[s].is_none()) {
                Some(s) => pad.layers[s] = Some(layer),
                None => unplaced.push(layer),
            }
        }
        for layer in unplaced {
            if let Some(s) = pad.free_slot() {
                pad.layers[s] = Some(layer);
            }
        }
        pad
    }
}

impl From<&Document> for SavedDoc {
    fn from(doc: &Document) -> Self {
        Self {
            kit_name: Some(doc.kit_name.clone()),
            base_key: Some(doc.base_key),
            view: Some(SavedView {
                selected_pad: doc.view.selected_pad,
                browser_dir: doc.view.browser_dir.as_deref().map(path_text),
                follow_keys: doc.view.follow_keys,
                sample_dir: doc.view.sample_dir.as_deref().map(path_text),
            }),
            pads: Some(doc.pads.iter().enumerate().filter(|(_, p)| !p.is_blank()).map(|(i, p)| SavedPad::from(i, p)).collect()),
            room: Some(doc.room.key().to_owned()),
        }
    }
}

impl From<SavedDoc> for Document {
    fn from(saved: SavedDoc) -> Self {
        let mut doc = match saved.pads {
            None => Document::synthetic(),
            Some(pads) => {
                let mut doc = Document::empty();
                for pad in pads {
                    if let Some(index) = pad.index.filter(|&i| i < PADS) {
                        doc.pads[index] = pad.load();
                    }
                }
                doc
            }
        };
        doc.room = saved.room.as_deref().and_then(RoomKind::from_key).unwrap_or_default();
        if let Some(name) = saved.kit_name {
            doc.kit_name = name;
        }
        if let Some(key) = saved.base_key {
            doc.base_key = key;
        }
        if let Some(view) = saved.view {
            doc.view = View {
                selected_pad: view.selected_pad,
                browser_dir: view.browser_dir.map(PathBuf::from),
                follow_keys: view.follow_keys,
                sample_dir: view.sample_dir.map(PathBuf::from),
            };
        }
        doc.sanitize();
        doc
    }
}

// ---- state and kit files ------------------------------------------------------------------

const FORMAT: &str = "dsds.pads";
const KIT_FORMAT: &str = "dsds.pads-kit";
const VERSION: u32 = 1;

/// The saved form of a plugin instance.
#[derive(Serialize, Deserialize)]
struct StateFile {
    format: String,
    version: u32,
    /// Parameter values by key, so parameters can be added or reordered later.
    #[serde(default, deserialize_with = "lenient::values64")]
    params: BTreeMap<String, f64>,
    #[serde(default, deserialize_with = "lenient::part")]
    doc: SavedDoc,
}

#[derive(Debug)]
pub enum StateError {
    /// Not written by this plugin.
    Foreign,
    /// Written by a newer version than this build understands.
    TooNew(u32),
    Corrupt(String),
}

impl std::fmt::Display for StateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Foreign => write!(f, "this was not saved by Pads"),
            Self::TooNew(v) => write!(f, "this was saved by a newer version of Pads (format {v})"),
            Self::Corrupt(e) => write!(f, "the data is damaged: {e}"),
        }
    }
}

impl std::error::Error for StateError {}

fn to_json(file: &StateFile) -> Vec<u8> {
    serde_json::to_vec(file).expect("state is plain data and always serializes")
}

fn parse(bytes: &[u8], formats: &[&str]) -> Result<StateFile, StateError> {
    let file: StateFile = serde_json::from_slice(bytes).map_err(|e| StateError::Corrupt(e.to_string()))?;
    if !formats.contains(&file.format.as_str()) {
        return Err(StateError::Foreign);
    }
    if file.version > VERSION {
        return Err(StateError::TooNew(file.version));
    }
    Ok(file)
}

/// The plugin's state: the parameters and the whole document.
pub fn save_state(params: &Params, doc: &Document) -> Vec<u8> {
    to_json(&StateFile {
        format: FORMAT.to_owned(),
        version: VERSION,
        params: params.defs().iter().enumerate().map(|(i, d)| (d.key.to_owned(), params.get(i))).collect(),
        doc: SavedDoc::from(doc),
    })
}

/// Reads a state written by [`save_state`]: the parameter values by key and the document.
pub fn load_state(bytes: &[u8]) -> Result<(BTreeMap<String, f64>, Document), StateError> {
    let file = parse(bytes, &[FORMAT])?;
    Ok((file.params, Document::from(file.doc)))
}

/// A kit file: the kit's name and pads (no parameters, keys or view).
pub fn save_kit(doc: &Document) -> Vec<u8> {
    let mut saved = SavedDoc::from(doc);
    saved.base_key = None;
    saved.view = None;
    to_json(&StateFile { format: KIT_FORMAT.to_owned(), version: VERSION, params: BTreeMap::new(), doc: saved })
}

/// Reads a kit file, or the kit of a saved plugin state. Only the kit name and the pads of the
/// result mean anything.
pub fn load_kit(bytes: &[u8]) -> Result<Document, StateError> {
    let file = parse(bytes, &[KIT_FORMAT, FORMAT])?;
    Ok(Document::from(SavedDoc { base_key: None, view: None, ..file.doc }))
}

