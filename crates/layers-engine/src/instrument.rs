//! What an instrument is: plain types, saved as JSON through serde.
//!
//! Every field has a default and may be left out of the JSON, unknown fields are ignored, and
//! [`Instrument::sanitize`] brings whatever was read into range, so another program can write just
//! what it cares about. Positions in a sample are frames of the file, times are seconds or beats as
//! the field says, levels are decibels, pitches semitones, keys MIDI numbers (60 is the C that
//! trackers call C-5 and [`dsp_kit::spec::note_name`] calls C4).

use crate::envelope::{Adsr, Envelopes};
use crate::filter::Filter;
use crate::generate::Wave;
use crate::raw::RawFormat;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Most layers in an instrument.
pub const LAYERS: usize = 16;
/// Stereo outputs: the main one and seven more.
pub const OUTPUTS: usize = 8;
/// Choke groups are numbered 1 to this; 0 is none.
pub const CHOKE_GROUPS: u8 = 16;
/// Most slices of a layer: one for each key.
pub const SLICES: usize = 128;
/// Gain before the clipper: the bottom is silence.
pub const MIN_GAIN: f32 = -60.0;
pub const MAX_GAIN: f32 = 36.0;
/// Levels after the clipper: the bottom is silence.
pub const MIN_LEVEL: f32 = -60.0;
pub const MAX_LEVEL: f32 = 12.0;
/// Longest name, in characters.
pub const MAX_NAME: usize = 48;
/// The key a new layer plays its file at, unchanged.
pub const DEFAULT_ROOT: u8 = 60;

/// One instrument: up to [`LAYERS`] layers and the envelopes they share.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Instrument {
    pub name: String,
    pub layers: Vec<Layer>,
    /// Which of the layers that match a note play it.
    pub pick: Pick,
    /// The breakpoint envelopes and the fade-out. A layer may have its own.
    pub envelopes: Envelopes,
}

/// Which of the layers that match a note play it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pick {
    /// Every one of them, stacked.
    #[default]
    All,
    /// One at a time, in turn.
    Turn,
    /// One at random, never the same twice running.
    Random,
}

/// Where a layer's sound comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    None,
    /// A file, by its absolute path. With `raw` empty an audio file is decoded, and anything else is
    /// read as bytes in the default [`RawFormat`]; with a format given, the file is always read as
    /// bytes, whatever it is.
    File {
        path: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raw: Option<RawFormat>,
    },
    /// A built-in sound.
    Wave(Wave),
}

impl Source {
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::File { path: path.into(), raw: None }
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::File { path, .. } => Some(path),
            _ => None,
        }
    }

    /// What it is, in a word or two: the file's name without its extension, or the wave.
    pub fn name(&self) -> String {
        match self {
            Self::None => "Empty".to_owned(),
            Self::File { path, .. } => {
                path.file_stem().map_or_else(|| path.to_string_lossy().into_owned(), |s| s.to_string_lossy().into_owned())
            }
            Self::Wave(wave) => wave.name().to_owned(),
        }
    }
}

/// How a loop repeats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopMode {
    #[default]
    Off,
    Forward,
    /// Forth and back.
    PingPong,
}

/// A part of the sample that repeats: frames `start..end` of the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Loop {
    pub mode: LoopMode,
    pub start: u32,
    /// None: up to the end of the layer.
    pub end: Option<u32>,
    /// Milliseconds over which the end of a forward loop is faded into what comes before its start,
    /// so that a loop that does not fit is smooth. It needs that much sound before the start.
    pub crossfade: f32,
}

impl Loop {
    pub fn forward(start: u32, end: u32) -> Self {
        Self { mode: LoopMode::Forward, start, end: Some(end), crossfade: 0.0 }
    }

    pub fn ping_pong(start: u32, end: u32) -> Self {
        Self { mode: LoopMode::PingPong, start, end: Some(end), crossfade: 0.0 }
    }

    pub fn is_on(&self) -> bool {
        self.mode != LoopMode::Off
    }
}

/// How the sample is read between its frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    /// The nearest frame before, as the first samplers did it: bright and gritty when pitched down.
    Stepped,
    Linear,
    Cubic,
    /// Band-limited: no aliasing at any pitch.
    #[default]
    Sinc,
}

/// Whether a note-off means anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    /// The sound is released when the key comes up.
    #[default]
    Gated,
    /// The sound plays to its end, whatever the key does. (A layer with a loop on is gated anyway:
    /// it would never end.)
    OneShot,
}

/// What the gain drives the sample into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Clip {
    /// Flat at full scale.
    #[default]
    Hard,
    /// Bends towards full scale.
    Soft,
    /// Folds back what goes over full scale.
    Fold,
    /// Nothing: the gain is only a gain.
    Off,
}

/// Slice markers on a layer's sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Slices {
    /// Slice `n` (from 0) is played by the key `base_key + n`, at the pitch of the file. The
    /// layer's root key and its loops then mean nothing.
    pub on: bool,
    pub base_key: u8,
    /// Frames where slices start, ascending. Each plays to the next marker, the last to the end of
    /// the layer.
    pub markers: Vec<u32>,
    /// Play on past the next marker, to the end of the layer.
    pub through: bool,
}

impl Default for Slices {
    fn default() -> Self {
        Self { on: false, base_key: 36, markers: Vec::new(), through: false }
    }
}

/// Changing the length without the pitch, as the rack samplers did it: the sound is cut into
/// cycles of equal length, which are repeated or skipped.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stretch {
    pub on: bool,
    /// How fast the sound goes by: 1 is as recorded, 0.5 half as fast (twice as long). 0.25 to 4.
    pub speed: f32,
    /// Milliseconds: below about 30 the cycles are heard as a metallic tone.
    pub cycle: f32,
    /// 0 to 1: the part of each cycle in which it is faded into the next. 0 cuts from one to the next.
    pub crossfade: f32,
    /// The length does not depend on the key either: high and low notes take equally long.
    pub keep_time: bool,
}

impl Default for Stretch {
    fn default() -> Self {
        Self { on: false, speed: 1.0, cycle: 50.0, crossfade: 0.25, keep_time: false }
    }
}

/// One sample and how it is played.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    /// May be empty: the layer is then called after its source.
    pub name: String,
    pub source: Source,
    pub mute: bool,
    /// Lowest and highest key that play it.
    pub keys: [u8; 2],
    /// Lowest and highest velocity (1 to 127) that play it.
    pub velocities: [u8; 2],
    /// The key that plays the file at its own pitch.
    pub root: u8,
    /// Semitones up or down.
    pub tune: f32,
    /// Hundredths of a semitone up or down.
    pub cents: f32,
    /// How much the pitch follows the key: 1 is a semitone for each key, 0 the same pitch on all.
    pub key_tracking: f32,

    /// Decibels before the clipper, [`MIN_GAIN`] (silence) to [`MAX_GAIN`].
    pub gain: f32,
    pub clip: Clip,
    /// Decibels after the clipper, [`MIN_LEVEL`] (silence) to [`MAX_LEVEL`].
    pub level: f32,
    /// -1 (left) to 1 (right).
    pub pan: f32,

    /// The part of the file that plays, in frames; an `end` of None is the end of the file.
    pub start: u32,
    pub end: Option<u32>,
    pub reverse: bool,
    /// Repeats for as long as the sound lasts.
    #[serde(rename = "loop")]
    pub main_loop: Loop,
    /// Repeats while the key is down, in place of the other loop, and is left when it comes up.
    pub sustain_loop: Loop,
    pub trigger: Trigger,
    pub quality: Quality,
    pub slices: Slices,
    pub stretch: Stretch,

    /// Layers with the same number (1 to [`CHOKE_GROUPS`]) silence each other; 0 is none.
    pub choke: u8,
    /// 0 is the main output, 1 to 7 the others.
    pub output: u8,

    /// The layer's own breakpoint envelopes and fade-out, in place of all of the instrument's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub envelopes: Option<Envelopes>,
    /// Its own attack, decay, sustain and release, in place of the parameters'.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adsr: Option<Adsr>,
    /// Its own filter, in place of the parameters'.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<Filter>,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            name: String::new(),
            source: Source::None,
            mute: false,
            keys: [0, 127],
            velocities: [1, 127],
            root: DEFAULT_ROOT,
            tune: 0.0,
            cents: 0.0,
            key_tracking: 1.0,
            gain: 0.0,
            clip: Clip::Hard,
            level: 0.0,
            pan: 0.0,
            start: 0,
            end: None,
            reverse: false,
            main_loop: Loop::default(),
            sustain_loop: Loop::default(),
            trigger: Trigger::Gated,
            quality: Quality::Sinc,
            slices: Slices::default(),
            stretch: Stretch::default(),
            choke: 0,
            output: 0,
            envelopes: None,
            adsr: None,
            filter: None,
        }
    }
}

impl Layer {
    pub fn new(source: Source) -> Self {
        Self { source, ..Self::default() }
    }

    /// The whole of a file, at its own pitch on [`DEFAULT_ROOT`].
    pub fn file(path: impl Into<PathBuf>) -> Self {
        Self::new(Source::file(path))
    }

    /// A built-in sound on its own key, looping if it is a wave.
    pub fn wave(wave: Wave) -> Self {
        Self { root: wave.root(), main_loop: wave.loops(), ..Self::new(Source::Wave(wave)) }
    }

    /// What it is called: its name, or what it plays.
    pub fn label(&self) -> String {
        if self.name.trim().is_empty() {
            self.source.name()
        } else {
            self.name.clone()
        }
    }

    /// Whether a note may play it: the key is in its range (or on one of its slices), the velocity
    /// (1 to 127) too, and it is not muted.
    pub fn matches(&self, key: u8, velocity: u8) -> bool {
        !self.mute
            && (self.keys[0]..=self.keys[1]).contains(&key)
            && (self.velocities[0]..=self.velocities[1]).contains(&velocity)
            && (!self.slices.on || self.slice_of(key).is_some())
    }

    /// The slice that `key` plays, if slicing is on and there is one.
    pub fn slice_of(&self, key: u8) -> Option<usize> {
        let slice = usize::from(key.checked_sub(self.slices.base_key)?);
        (self.slices.on && slice < self.slices.markers.len()).then_some(slice)
    }

    /// The frames that `slice` (or, for None, the layer) plays of a file of `frames` frames.
    pub fn region(&self, slice: Option<usize>, frames: usize) -> [usize; 2] {
        let end = self.end.map_or(frames, |e| (e as usize).min(frames));
        let start = (self.start as usize).min(end);
        let Some(slice) = slice else { return [start, end] };
        let markers = &self.slices.markers;
        let from = markers.get(slice).map_or(end, |m| (*m as usize).clamp(start, end));
        let next = if self.slices.through { None } else { markers.get(slice + 1) };
        [from, next.map_or(end, |m| (*m as usize).clamp(from, end))]
    }

    /// Whether a key that comes up releases it.
    pub fn is_gated(&self) -> bool {
        self.trigger == Trigger::Gated || (!self.slices.on && (self.main_loop.is_on() || self.sustain_loop.is_on()))
    }

    pub fn sanitize(&mut self) {
        clean_name(&mut self.name);
        self.keys = ordered(self.keys, 0, 127);
        self.velocities = ordered(self.velocities, 1, 127);
        self.root = self.root.min(127);
        fit(&mut self.tune, -96.0, 96.0, 0.0);
        fit(&mut self.cents, -100.0, 100.0, 0.0);
        fit(&mut self.key_tracking, -2.0, 2.0, 1.0);
        fit(&mut self.gain, MIN_GAIN, MAX_GAIN, 0.0);
        fit(&mut self.level, MIN_LEVEL, MAX_LEVEL, 0.0);
        fit(&mut self.pan, -1.0, 1.0, 0.0);
        if let Some(end) = &mut self.end {
            *end = (*end).max(self.start.saturating_add(1));
        }
        for l in [&mut self.main_loop, &mut self.sustain_loop] {
            if let Some(end) = &mut l.end {
                *end = (*end).max(l.start.saturating_add(1));
            }
            fit(&mut l.crossfade, 0.0, 1000.0, 0.0);
        }
        let s = &mut self.slices;
        s.base_key = s.base_key.min(127);
        s.markers.sort_unstable();
        s.markers.dedup();
        s.markers.truncate(SLICES);
        let s = &mut self.stretch;
        fit(&mut s.speed, 0.25, 4.0, 1.0);
        fit(&mut s.cycle, 2.0, 500.0, 50.0);
        fit(&mut s.crossfade, 0.0, 1.0, 0.25);
        self.choke = self.choke.min(CHOKE_GROUPS);
        self.output = self.output.min(OUTPUTS as u8 - 1);
        if let Source::File { raw: Some(raw), .. } = &mut self.source {
            raw.sanitize();
        }
        if let Some(e) = &mut self.envelopes {
            e.sanitize();
        }
        if let Some(a) = &mut self.adsr {
            a.sanitize();
        }
        if let Some(f) = &mut self.filter {
            f.sanitize();
        }
    }
}

impl Instrument {
    /// An instrument of one layer, called after it.
    pub fn of(layer: Layer) -> Self {
        Self { name: layer.label(), layers: vec![layer], ..Self::default() }
    }

    /// One file, played at its own pitch on C-5 (60).
    pub fn from_file(path: impl Into<PathBuf>) -> Self {
        Self::of(Layer::file(path))
    }

    /// A chopped loop: the file at `path` cut at `markers` (frames where slices start, such as
    /// [`sample_kit::slice::grid`] and [`sample_kit::slice::transients`] return), on consecutive keys
    /// from `base_key` up. Slices play as long as the key is held; with the parameter "New Note
    /// Scope" at "Layer" each one silences the one before.
    ///
    /// ```
    /// use layers_engine::{Instrument, State};
    /// use sample_kit::slice::grid;
    ///
    /// // A file of 96000 frames, cut into 16 even slices from C-3 (36) up.
    /// let break_ = Instrument::sliced("/loops/break.wav", &grid(96_000, 16), 36);
    /// assert_eq!(break_.layers[0].slice_of(37), Some(1));
    /// let state = State::new(break_).with("new_note_scope", 1.0);
    /// let bytes = state.to_json(); // what the plugin loads as its state
    /// # assert!(State::from_json(&bytes).is_ok());
    /// ```
    pub fn sliced(path: impl Into<PathBuf>, markers: &[usize], base_key: u8) -> Self {
        let mut layer = Layer::file(path);
        layer.set_slices(markers, base_key);
        Self::of(layer)
    }

    /// Brings everything into range. Call after reading an instrument from somewhere.
    pub fn sanitize(&mut self) {
        clean_name(&mut self.name);
        self.layers.truncate(LAYERS);
        for layer in &mut self.layers {
            layer.sanitize();
        }
        self.envelopes.sanitize();
    }
}

impl Layer {
    /// Turns slicing on with these markers, slice 0 on `base_key`.
    pub fn set_slices(&mut self, markers: &[usize], base_key: u8) {
        self.slices.on = true;
        self.slices.base_key = base_key;
        self.slices.markers = markers.iter().filter_map(|m| u32::try_from(*m).ok()).collect();
        self.sanitize();
    }
}

/// `v` within `lo..=hi`; `default` if it is no number.
pub(crate) fn fit(v: &mut f32, lo: f32, hi: f32, default: f32) {
    *v = if v.is_nan() { default } else { v.clamp(lo, hi) };
}

fn ordered([a, b]: [u8; 2], lo: u8, hi: u8) -> [u8; 2] {
    let (a, b) = (a.clamp(lo, hi), b.clamp(lo, hi));
    [a.min(b), a.max(b)]
}

fn clean_name(name: &mut String) {
    if name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        *name = name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_lie_on_consecutive_keys_and_end_at_the_next_marker() {
        let mut layer = Layer::file("/a.wav");
        layer.set_slices(&[0, 300, 100, 300], 36);
        assert_eq!(layer.slices.markers, [0, 100, 300], "in order, each once");
        assert_eq!([35, 36, 38, 39].map(|k| layer.slice_of(k)), [None, Some(0), Some(2), None]);
        assert_eq!([0, 1, 2].map(|s| layer.region(Some(s), 1000)), [[0, 100], [100, 300], [300, 1000]]);
        assert!(layer.matches(36, 100) && !layer.matches(39, 100));
        layer.slices.through = true;
        assert_eq!(layer.region(Some(1), 1000), [100, 1000]);
        layer.end = Some(200);
        assert_eq!([0, 1, 2].map(|s| layer.region(Some(s), 1000)), [[0, 200], [100, 200], [200, 200]], "within the layer");
        layer.slices.on = false;
        assert_eq!((layer.slice_of(36), layer.region(None, 150)), (None, [0, 150]));
    }

    #[test]
    fn a_minimal_json_is_enough_and_unknown_fields_are_ignored() {
        let json = r#"{"layers":[{"source":{"file":{"path":"/x/kick.wav"}},"gain":24,"later":true}],"future":1}"#;
        let i: Instrument = serde_json::from_str(json).unwrap();
        assert_eq!(i.layers, [Layer { gain: 24.0, ..Layer::file("/x/kick.wav") }]);
        assert_eq!(i.layers[0].label(), "kick");
        let json = r#"{"layers":[{"source":{"wave":"kick"},"loop":{"mode":"ping_pong","start":4,"end":9}}]}"#;
        let i: Instrument = serde_json::from_str(json).unwrap();
        assert_eq!((&i.layers[0].source, i.layers[0].main_loop), (&Source::Wave(Wave::Kick), Loop::ping_pong(4, 9)));
    }

    #[test]
    fn whatever_was_read_is_brought_into_range() {
        let mut i = Instrument { layers: vec![Layer::default(); 20], name: "a\nb".into(), ..Instrument::default() };
        let l = &mut i.layers[0];
        l.keys = [100, 10];
        l.velocities = [0, 255];
        l.gain = 200.0;
        l.level = f32::NAN;
        (l.start, l.end) = (10, Some(3));
        l.output = 99;
        l.stretch.speed = 0.0;
        i.sanitize();
        assert_eq!((i.layers.len(), i.name.as_str()), (LAYERS, "ab"));
        let l = &i.layers[0];
        assert_eq!((l.keys, l.velocities, l.gain, l.level), ([10, 100], [1, 127], MAX_GAIN, 0.0));
        assert_eq!((l.start, l.end, l.output, l.stretch.speed), (10, Some(11), 7, 0.25));
    }
}
