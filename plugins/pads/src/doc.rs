//! Everything the user edits that is not an automatable parameter: the kit (its pads, their
//! layers and sounds), where its keys sit, and a few editor conveniences. Also the operations the
//! editor performs on it, how it is saved, and how it becomes the engine's [`Kit`].
//!
//! The operations are plain functions of the document: they check their indices and do nothing
//! (returning `false`, `None` or an empty result) when one is out of range, so the editor can call
//! them freely.
//!
//! Saved state is JSON keyed by name throughout: pad and layer values by spec key, synthesized
//! sounds by [`Model::key`] and their model's own spec keys. Unknown keys are ignored, missing
//! values take their defaults and every value is brought into range, so the engine can add, drop
//! or reorder parameters without breaking saved projects. Pads and layer slots holding nothing are
//! not written at all. Sample layers store the file's absolute path; the audio itself is not
//! saved. Kit files (`.padskit`) use the same document format.

use crate::pool::SamplePool;
use drum_synth::{Model, Sound};
use pads_engine::{
    factory_kit, factory_pad_names, layer_index, pad_index, Kit, Layer, Pad, Source, BANK_PADS, CHOKE_GROUPS, LAYERS,
    LAYER_PARAMS, LAYER_SPECS, PADS, PAD_PARAMS, PAD_SPECS,
};
use plugin_kit::browser::is_audio_file;
use plugin_kit::Params;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Longest pad or kit name, in characters.
pub const MAX_NAME: usize = 32;
/// Pad colours are palette indices 1 to this; 0 is the automatic colour.
pub const COLORS: u8 = 16;
/// Key of pad 1 unless the user moves the pads: C2, as on a General MIDI drum map.
pub const DEFAULT_BASE_KEY: u8 = 36;
/// Highest key of pad 1 that keeps every pad on the keyboard.
pub const MAX_BASE_KEY: u8 = (128 - PADS) as u8;
/// File extension of kit files, without the dot.
pub const KIT_EXTENSION: &str = "padskit";
/// Name of the factory kit.
pub const FACTORY_KIT_NAME: &str = "Factory";

// ---- sources and layers -------------------------------------------------------------------

/// What a layer plays.
#[derive(Clone, Debug, PartialEq)]
pub enum SourceDoc {
    /// A synthesized drum.
    Synth(Sound),
    /// Frames `start..end` of the audio file at `path` (absolute). `end == u32::MAX` plays to the
    /// end of the file.
    Sample { path: PathBuf, start: u32, end: u32 },
}

impl SourceDoc {
    /// The whole of a file.
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::Sample { path: path.into(), start: 0, end: u32::MAX }
    }

    /// The file this source plays, if it plays one.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Sample { path, .. } => Some(path),
            Self::Synth(_) => None,
        }
    }

    pub fn is_synth(&self) -> bool {
        matches!(self, Self::Synth(_))
    }

    /// What it is, in a word or two: the file's name without its extension, or the drum model.
    pub fn name(&self) -> String {
        match self {
            Self::Synth(sound) => sound.model.name().to_owned(),
            Self::Sample { path, .. } => file_stem(path),
        }
    }
}

/// One sound of a pad: what it plays and how ([`LAYER_SPECS`] values, plain units).
#[derive(Clone, Debug, PartialEq)]
pub struct LayerDoc {
    pub source: SourceDoc,
    /// By [`LAYER_SPECS`] index.
    pub values: [f32; LAYER_PARAMS],
    /// A muted layer is never chosen and does not sound.
    pub mute: bool,
}

impl LayerDoc {
    /// `source` with every parameter at its default.
    pub fn new(source: SourceDoc) -> Self {
        Self { source, values: LAYER_SPECS.map(|s| s.default), mute: false }
    }

    /// A synthesized drum, set up as in the factory kit: the model's own velocity response
    /// alone sets how loud and bright a hit is ("Velocity to level" at 100 %).
    pub fn synth(sound: Sound) -> Self {
        Self::new(SourceDoc::Synth(sound)).with("vel_level", 1.0)
    }

    /// The whole of an audio file.
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::new(SourceDoc::file(path))
    }

    /// The same layer with parameter `key` set to `value` (in range). Unknown keys are ignored.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        self.set(key, value);
        self
    }

    /// Sets parameter `key` (in range); false for an unknown key.
    pub fn set(&mut self, key: &str, value: f32) -> bool {
        let Some(i) = layer_index(key) else { return false };
        self.values[i] = LAYER_SPECS[i].sanitize(value);
        true
    }

    /// Value of parameter `key`; 0 for unknown keys.
    pub fn get(&self, key: &str) -> f32 {
        layer_index(key).map_or(0.0, |i| self.values[i])
    }

    fn sanitize(&mut self) {
        self.values = std::array::from_fn(|i| LAYER_SPECS[i].sanitize(self.values[i]));
        if let SourceDoc::Synth(sound) = &mut self.source {
            *sound = sound.sanitized();
        }
    }
}

// ---- pads ---------------------------------------------------------------------------------

/// One pad: its name, colour, [`PAD_SPECS`] values and up to [`LAYERS`] layers.
#[derive(Clone, Debug, PartialEq)]
pub struct PadDoc {
    /// What the user calls it; may be empty (see [`Document::label`]).
    pub name: String,
    /// Palette index, 1 to [`COLORS`]; 0 picks a colour automatically.
    pub color: u8,
    /// By [`PAD_SPECS`] index, plain units.
    pub values: [f32; PAD_PARAMS],
    /// Fixed slots: their order is the order round-robin plays them in.
    pub layers: [Option<LayerDoc>; LAYERS],
}

impl Default for PadDoc {
    fn default() -> Self {
        Self::new()
    }
}

impl PadDoc {
    /// No name, no layers, every value at its default.
    pub fn new() -> Self {
        Self { name: String::new(), color: 0, values: PAD_SPECS.map(|s| s.default), layers: [const { None }; LAYERS] }
    }

    /// Whether the pad has no layers (it plays nothing).
    pub fn is_empty(&self) -> bool {
        self.layers.iter().all(Option::is_none)
    }

    /// Whether the pad is exactly as [`PadDoc::new`] makes it: nothing worth saving.
    pub fn is_blank(&self) -> bool {
        *self == Self::new()
    }

    pub fn layer_count(&self) -> usize {
        self.layers.iter().flatten().count()
    }

    /// The first empty layer slot.
    pub fn free_slot(&self) -> Option<usize> {
        self.layers.iter().position(Option::is_none)
    }

    /// The same pad with parameter `key` set to `value` (in range). Unknown keys are ignored.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        self.set(key, value);
        self
    }

    /// Sets parameter `key` (in range); false for an unknown key.
    pub fn set(&mut self, key: &str, value: f32) -> bool {
        let Some(i) = pad_index(key) else { return false };
        self.values[i] = PAD_SPECS[i].sanitize(value);
        true
    }

    /// Value of parameter `key`; 0 for unknown keys.
    pub fn get(&self, key: &str) -> f32 {
        pad_index(key).map_or(0.0, |i| self.values[i])
    }

    fn sanitize(&mut self) {
        if self.name.chars().count() > MAX_NAME || self.name.chars().any(char::is_control) {
            self.name = clean_name(&self.name);
        }
        if self.color > COLORS {
            self.color = 0;
        }
        self.values = std::array::from_fn(|i| PAD_SPECS[i].sanitize(self.values[i]));
        for layer in self.layers.iter_mut().flatten() {
            layer.sanitize();
        }
    }
}

// ---- the document -------------------------------------------------------------------------

/// Editor conveniences that are saved with the project but are not part of the kit: undo does
/// not touch them and changing them does not count as a change to the project.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// The pad the editor shows (0..64); its bank is the bank on screen.
    pub selected_pad: usize,
    /// The folder the file browser was last in.
    pub browser_dir: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub kit_name: String,
    /// Always [`PADS`] long: bank A is pads 0..16, bank B 16..32, and so on.
    pub pads: Vec<PadDoc>,
    /// Key of pad 1; pad `n` sits `n − 1` keys above it.
    pub base_key: u8,
    pub view: View,
}

impl Default for Document {
    /// The factory kit.
    fn default() -> Self {
        Self::factory()
    }
}

/// How [`Document::drop_files`] places several files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropAs {
    /// Every file becomes a new layer of the one pad.
    Layers,
    /// One file per pad, from the pad dropped on upwards.
    Pads,
}

/// The pad that `key` plays when pad 1 is on `base_key`.
pub fn pad_at(base_key: u8, key: u8) -> Option<usize> {
    let pad = usize::from(key.checked_sub(base_key)?);
    (pad < PADS).then_some(pad)
}

/// The bank (0..4, "A" to "D") pad `pad` is in.
pub fn bank_of(pad: usize) -> usize {
    (pad / BANK_PADS).min(PADS / BANK_PADS - 1)
}

/// `name` without control characters, at most [`MAX_NAME`] characters long.
pub fn clean_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect()
}

/// A file's name without its extension.
fn file_stem(path: &Path) -> String {
    path.file_stem().map_or_else(|| path.to_string_lossy().into_owned(), |s| s.to_string_lossy().into_owned())
}

/// "`stem` `n`", with the stem shortened so the whole fits in [`MAX_NAME`].
fn numbered(stem: &str, n: usize) -> String {
    let suffix = format!(" {n}");
    let room = MAX_NAME.saturating_sub(suffix.chars().count());
    let mut name: String = clean_name(stem).chars().take(room).collect();
    name.push_str(&suffix);
    name
}

impl Document {
    /// The engine's factory kit, its pads named, from C2.
    pub fn factory() -> Self {
        let kit = factory_kit();
        let names = factory_pad_names();
        let pads = kit
            .pads
            .iter()
            .enumerate()
            .map(|(i, pad)| {
                let mut doc = PadDoc::from_pad(pad);
                if let Some(name) = names.get(i) {
                    doc.name = (*name).to_owned();
                }
                doc
            })
            .collect();
        Self { kit_name: FACTORY_KIT_NAME.to_owned(), pads, base_key: DEFAULT_BASE_KEY, view: View::default() }
    }

    /// No pads filled, an unnamed kit.
    pub fn empty() -> Self {
        Self { kit_name: String::new(), pads: vec![PadDoc::new(); PADS], base_key: DEFAULT_BASE_KEY, view: View::default() }
    }

    /// Repairs anything out of range. Call after loading and after edits.
    pub fn sanitize(&mut self) {
        self.pads.resize_with(PADS, PadDoc::new);
        for pad in &mut self.pads {
            pad.sanitize();
        }
        if self.kit_name.chars().count() > MAX_NAME || self.kit_name.chars().any(char::is_control) {
            self.kit_name = clean_name(&self.kit_name);
        }
        self.base_key = self.base_key.min(MAX_BASE_KEY);
        self.view.selected_pad = self.view.selected_pad.min(PADS - 1);
    }

    /// Whether `other` holds the same kit and keys, whatever its [`View`].
    pub fn same_kit(&self, other: &Document) -> bool {
        self.kit_name == other.kit_name && self.base_key == other.base_key && self.pads == other.pads
    }

    // ---- keys and labels ----------------------------------------------------------------------

    /// The key that plays pad `pad`, if it is on the keyboard.
    pub fn key_of(&self, pad: usize) -> Option<u8> {
        let key = usize::from(self.base_key) + pad;
        (pad < PADS && key <= 127).then_some(key as u8)
    }

    /// The pad that `key` plays.
    pub fn pad_at_key(&self, key: u8) -> Option<usize> {
        pad_at(self.base_key, key)
    }

    /// What pad `pad` is called: its name; for a pad without one, what its first layer plays;
    /// for an empty pad, "Pad N".
    pub fn label(&self, pad: usize) -> String {
        let Some(p) = self.pads.get(pad) else { return String::new() };
        let name = p.name.trim();
        if !name.is_empty() {
            return name.to_owned();
        }
        match p.layers.iter().flatten().next() {
            Some(layer) => layer.source.name(),
            None => format!("Pad {}", pad + 1),
        }
    }

    /// The key and label of every pad that plays something, in key order, for hosts that label
    /// their piano roll.
    pub fn key_names(&self) -> Vec<(u8, String)> {
        (0..PADS).filter(|&i| !self.pads[i].is_empty()).filter_map(|i| Some((self.key_of(i)?, self.label(i)))).collect()
    }

    /// Every file the kit plays, each once.
    pub fn sample_paths(&self) -> BTreeSet<&Path> {
        self.pads.iter().flat_map(|p| p.layers.iter().flatten()).filter_map(|l| l.source.path()).collect()
    }

    // ---- pads ---------------------------------------------------------------------------------

    /// Exchanges two pads (everything: layers, values, name, colour). Links follow: a pad that
    /// was linked to one of them is linked to the same pad at its new place.
    pub fn swap_pads(&mut self, a: usize, b: usize) -> bool {
        if a >= PADS || b >= PADS || self.pads.len() < PADS {
            return false;
        }
        self.pads.swap(a, b);
        let Some(link) = pad_index("link") else { return true };
        let (na, nb) = ((a + 1) as f32, (b + 1) as f32);
        for pad in &mut self.pads {
            let v = &mut pad.values[link];
            if *v == na {
                *v = nb;
            } else if *v == nb {
                *v = na;
            }
        }
        true
    }

    /// Makes pad `to` a copy of pad `from`.
    pub fn copy_pad(&mut self, from: usize, to: usize) -> bool {
        let Some(pad) = self.pads.get(from).cloned() else { return false };
        let Some(slot) = self.pads.get_mut(to) else { return false };
        *slot = pad;
        true
    }

    /// Empties pad `pad`: no layers, no name, every value at its default.
    pub fn clear_pad(&mut self, pad: usize) -> bool {
        let Some(slot) = self.pads.get_mut(pad) else { return false };
        *slot = PadDoc::new();
        true
    }

    /// Renames pad `pad` (control characters removed, at most [`MAX_NAME`] characters).
    pub fn rename_pad(&mut self, pad: usize, name: &str) -> bool {
        let Some(slot) = self.pads.get_mut(pad) else { return false };
        slot.name = clean_name(name);
        true
    }

    /// Sets the palette colour of pad `pad` (0 is automatic; out-of-palette values are too).
    pub fn set_pad_color(&mut self, pad: usize, color: u8) -> bool {
        let Some(slot) = self.pads.get_mut(pad) else { return false };
        slot.color = if color > COLORS { 0 } else { color };
        true
    }

    /// Makes pad `pad` a fresh pad named `name` that plays `sound` (see [`LayerDoc::synth`]).
    pub fn init_pad_with_sound(&mut self, pad: usize, name: &str, sound: Sound) -> bool {
        let Some(slot) = self.pads.get_mut(pad) else { return false };
        let mut fresh = PadDoc::new();
        fresh.name = clean_name(name);
        fresh.layers[0] = Some(LayerDoc::synth(sound));
        *slot = fresh;
        true
    }

    // ---- layers -------------------------------------------------------------------------------

    /// The layer in slot `layer` of pad `pad`.
    pub fn layer(&self, pad: usize, layer: usize) -> Option<&LayerDoc> {
        self.pads.get(pad)?.layers.get(layer)?.as_ref()
    }

    /// Mutable access to the layer in slot `layer` of pad `pad`.
    pub fn layer_mut(&mut self, pad: usize, layer: usize) -> Option<&mut LayerDoc> {
        self.pads.get_mut(pad)?.layers.get_mut(layer)?.as_mut()
    }

    /// Puts `layer` in the first free slot of pad `pad` and returns the slot; None when the pad
    /// is full.
    pub fn add_layer(&mut self, pad: usize, layer: LayerDoc) -> Option<usize> {
        let p = self.pads.get_mut(pad)?;
        let slot = p.free_slot()?;
        p.layers[slot] = Some(layer);
        Some(slot)
    }

    /// Empties slot `layer` of pad `pad`; false if it was empty already.
    pub fn remove_layer(&mut self, pad: usize, layer: usize) -> bool {
        self.pads.get_mut(pad).and_then(|p| p.layers.get_mut(layer)).and_then(Option::take).is_some()
    }

    /// Moves the layer in slot `from` to slot `to`; the slots in between (empty ones included)
    /// shift by one toward `from`.
    pub fn move_layer(&mut self, pad: usize, from: usize, to: usize) -> bool {
        let Some(p) = self.pads.get_mut(pad) else { return false };
        if from >= LAYERS || to >= LAYERS || p.layers[from].is_none() {
            return false;
        }
        if from < to {
            p.layers[from..=to].rotate_left(1);
        } else {
            p.layers[to..=from].rotate_right(1);
        }
        true
    }

    /// Copies the layer in slot `layer` into the pad's first free slot and returns that slot.
    pub fn duplicate_layer(&mut self, pad: usize, layer: usize) -> Option<usize> {
        let copy = self.layer(pad, layer)?.clone();
        self.add_layer(pad, copy)
    }

    /// Gives slot `layer` of pad `pad` a new source, keeping its values; an empty slot gets a new
    /// layer with every value at its default.
    pub fn set_layer_source(&mut self, pad: usize, layer: usize, source: SourceDoc) -> bool {
        let Some(slot) = self.pads.get_mut(pad).and_then(|p| p.layers.get_mut(layer)) else { return false };
        match slot {
            Some(l) => l.source = source,
            None => *slot = Some(LayerDoc::new(source)),
        }
        true
    }

    // ---- slicing and files ----------------------------------------------------------------------

    /// Cuts the sample layer in slot `layer` of pad `pad` onto pads, one slice per pad, and
    /// returns the pads written.
    ///
    /// `cuts` are frames of the file where slices start, ascending; the first is where the first
    /// slice starts, and each slice ends where the next starts (the last where the layer ends).
    /// Cuts outside the layer's frames, and repeats, are ignored. Slice `k` replaces pad
    /// `first_pad + k` (as far as there are pads) with a pad that has the source pad's values and
    /// colour and one layer: a copy of the sliced layer playing just its slice. Each is named
    /// "`<file name> k+1`". With `exclusive`, the slice pads share a choke group, as both Cut and
    /// Cut by, so each slice silences the one still playing, like a chopped break: the lowest
    /// group no other pad uses, or the last group if all are taken.
    pub fn slice_to_pads(&mut self, pad: usize, layer: usize, cuts: &[usize], first_pad: usize, exclusive: bool) -> Range<usize> {
        let Some(source_layer) = self.layer(pad, layer).cloned() else { return 0..0 };
        let SourceDoc::Sample { path, start, end } = &source_layer.source else { return 0..0 };
        if first_pad >= PADS {
            return 0..0;
        }
        let (start, end) = (*start, *end);
        let mut starts: Vec<u32> = Vec::new();
        for &cut in cuts {
            let Ok(cut) = u32::try_from(cut) else { break };
            if cut == u32::MAX || (end != u32::MAX && cut >= end) {
                break;
            }
            if cut < start || starts.last().is_some_and(|&last| cut <= last) {
                continue;
            }
            starts.push(cut);
        }
        if starts.is_empty() {
            return 0..0;
        }
        let count = starts.len().min(PADS - first_pad);
        let written = first_pad..first_pad + count;
        let source_pad = &self.pads[pad];
        let (values, color) = (source_pad.values, source_pad.color);
        let stem = file_stem(path);
        let path = path.clone();
        let group = exclusive.then(|| self.free_choke_group(&written) as f32);
        for (k, &from) in starts.iter().take(count).enumerate() {
            let to = starts.get(k + 1).copied().unwrap_or(end);
            let mut layer = source_layer.clone();
            layer.source = SourceDoc::Sample { path: path.clone(), start: from, end: to };
            let mut slice = PadDoc { name: numbered(&stem, k + 1), color, values, layers: [const { None }; LAYERS] };
            slice.layers[0] = Some(layer);
            if let Some(group) = group {
                slice.set("cut", group);
                slice.set("cut_by", group);
            }
            self.pads[first_pad + k] = slice;
        }
        written
    }

    /// The lowest choke group (1..) that no pad outside `except` uses as Cut or Cut by; the last
    /// group when every one is taken.
    pub fn free_choke_group(&self, except: &Range<usize>) -> usize {
        let (cut, cut_by) = (pad_index("cut"), pad_index("cut_by"));
        let used = |group: usize| {
            self.pads.iter().enumerate().filter(|(i, _)| !except.contains(i)).any(|(_, p)| {
                [cut, cut_by].into_iter().flatten().any(|k| p.values[k] == group as f32)
            })
        };
        (1..=CHOKE_GROUPS).find(|&g| !used(g)).unwrap_or(CHOKE_GROUPS)
    }

    /// Puts audio files dropped on pad `pad` into the kit and returns how many were placed.
    /// Files that are not audio (by their extension) are skipped.
    ///
    /// * [`DropAs::Layers`]: each file is added as a new layer of the pad, while it has free
    ///   slots.
    /// * [`DropAs::Pads`]: file `k` goes to pad `pad + k`, while there are pads. An empty pad
    ///   gets it as its only layer; a pad that already plays something gets it as an extra layer,
    ///   if it has a free slot (otherwise that file is skipped). Nothing already there is lost;
    ///   to replace a pad's sound, clear it first.
    ///
    /// Either way, an empty pad without a name takes the name of its (first) file.
    pub fn drop_files(&mut self, pad: usize, paths: &[PathBuf], how: DropAs) -> usize {
        if pad >= self.pads.len() {
            return 0;
        }
        let files: Vec<&PathBuf> = paths.iter().filter(|p| is_audio_file(p)).collect();
        let mut placed = 0;
        let place = |doc: &mut Self, target: usize, file: &Path| {
            let named = doc.pads[target].is_empty() && doc.pads[target].name.trim().is_empty();
            let added = doc.add_layer(target, LayerDoc::file(file)).is_some();
            if added && named {
                doc.pads[target].name = clean_name(&file_stem(file));
            }
            added
        };
        match how {
            DropAs::Layers => {
                for file in files {
                    if !place(self, pad, file) {
                        break;
                    }
                    placed += 1;
                }
            }
            DropAs::Pads => {
                for (target, file) in (pad..PADS).zip(files) {
                    placed += usize::from(place(self, target, file));
                }
            }
        }
        placed
    }
}

impl PadDoc {
    /// The document form of an engine pad's synthesized layers (the engine holds samples as
    /// audio, without their file, so sample layers are left out).
    fn from_pad(pad: &Pad) -> Self {
        let layers = std::array::from_fn(|i| match &pad.layers[i] {
            Some(Layer { source: Source::Synth(sound), values, mute }) => {
                Some(LayerDoc { source: SourceDoc::Synth(*sound), values: *values, mute: *mute })
            }
            _ => None,
        });
        Self { name: String::new(), color: 0, values: pad.values, layers }
    }
}

/// The engine's kit for `doc`: sample layers get their audio from `pool`, and play nothing while
/// their file is loading, missing or unreadable.
pub fn build_kit(doc: &Document, pool: &SamplePool) -> Kit {
    let mut kit = Kit::new();
    for (pad, p) in kit.pads.iter_mut().zip(&doc.pads) {
        *pad = Pad { values: p.values, layers: std::array::from_fn(|i| p.layers[i].as_ref().map(|l| build_layer(l, pool))) };
    }
    kit
}

fn build_layer(layer: &LayerDoc, pool: &SamplePool) -> Layer {
    let source = match &layer.source {
        SourceDoc::Synth(sound) => Source::Synth(*sound),
        SourceDoc::Sample { path, start, end } => Source::Sample { data: pool.data(path), start: *start, end: *end },
    };
    Layer { source, values: layer.values, mute: layer.mute }
}

// ---- saved form ---------------------------------------------------------------------------

fn by_key<const N: usize>(specs: &[pads_engine::Spec; N], values: &[f32; N]) -> BTreeMap<String, f32> {
    specs.iter().zip(values).map(|(s, v)| (s.key.to_owned(), *v)).collect()
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedSynth {
    /// [`Model::key`].
    model: String,
    /// By the model's spec keys.
    values: BTreeMap<String, f32>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedSample {
    /// Absolute.
    path: String,
    start: u32,
    /// Absent: to the end of the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    end: Option<u32>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedLayer {
    /// Absent: the first free slot.
    #[serde(skip_serializing_if = "Option::is_none")]
    slot: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    synth: Option<SavedSynth>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sample: Option<SavedSample>,
    values: BTreeMap<String, f32>,
    mute: bool,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedPad {
    /// Pads without an index are ignored.
    index: Option<usize>,
    name: String,
    color: u8,
    values: BTreeMap<String, f32>,
    layers: Vec<SavedLayer>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedView {
    selected_pad: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    browser_dir: Option<String>,
}

/// The saved form of [`Document`]. A missing `pads` list means the factory kit; in a list,
/// missing pads are empty.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedDoc {
    #[serde(skip_serializing_if = "Option::is_none")]
    kit_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    base_key: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    view: Option<SavedView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pads: Option<Vec<SavedPad>>,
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
            }),
            pads: Some(doc.pads.iter().enumerate().filter(|(_, p)| !p.is_blank()).map(|(i, p)| SavedPad::from(i, p)).collect()),
        }
    }
}

impl From<SavedDoc> for Document {
    fn from(saved: SavedDoc) -> Self {
        let mut doc = match saved.pads {
            None => Document::factory(),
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
        if let Some(name) = saved.kit_name {
            doc.kit_name = name;
        }
        if let Some(key) = saved.base_key {
            doc.base_key = key;
        }
        if let Some(view) = saved.view {
            doc.view = View { selected_pad: view.selected_pad, browser_dir: view.browser_dir.map(PathBuf::from) };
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
    #[serde(default)]
    params: BTreeMap<String, f64>,
    #[serde(default)]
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

#[cfg(test)]
mod tests;
