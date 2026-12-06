//! The kit: 64 pads in four banks, each pad up to eight layers, and the parameters of both.
//!
//! A [`Layer`] plays one [`Source`] (a synthesized drum or a part of a sample) shaped by its
//! [`LAYER_SPECS`] values; a [`Pad`] stacks layers and processes their sum with its
//! [`PAD_SPECS`] values. Values are stored by spec index, in plain units (what the DSP uses);
//! editors draw one control per spec and saved state stores values by key.
//!
//! A [`Kit`] is built off the audio thread and handed to the engine as an `Arc<Kit>`.

use drum_synth::Sound;
pub use dsp_kit::spec::{Shape, Spec};
use sample_kit::SampleData;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

pub const BANKS: usize = 4;
pub const BANK_PADS: usize = 16;
pub const PADS: usize = BANKS * BANK_PADS;
/// Layers per pad.
pub const LAYERS: usize = 8;
/// Stereo output buses; 0 is the main output.
pub const OUTPUTS: usize = 16;
pub const CHOKE_GROUPS: usize = 8;
pub const LAYER_PARAMS: usize = 24;
pub const PAD_PARAMS: usize = 14;

/// Labels of the layer `filter` choices.
pub const FILTER_TYPES: [&str; 4] = ["Off", "Low-pass", "High-pass", "Band-pass"];
/// Labels of the pad `mode` choices.
pub const LAYER_MODES: [&str; 3] = ["All layers", "Round robin", "Random"];
/// Labels of the pad `voices` choices.
pub const VOICE_MODES: [&str; 2] = ["Mono", "Poly"];

// ---- spec tables --------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
const fn linear(key: &'static str, name: &'static str, min: f32, max: f32, default: f32, decimals: u8, unit: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Linear { decimals, unit }, hint }
}

#[allow(clippy::too_many_arguments)]
const fn log(key: &'static str, name: &'static str, min: f32, max: f32, default: f32, decimals: u8, unit: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Log { decimals, unit }, hint }
}

const fn percent(key: &'static str, name: &'static str, min: f32, max: f32, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Percent, hint }
}

const fn toggle(key: &'static str, name: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default: 0.0, shape: Shape::Toggle, hint }
}

const fn choice(key: &'static str, name: &'static str, labels: &'static [&'static str], default: usize, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: (labels.len() - 1) as f32, default: default as f32, shape: Shape::Choice(labels), hint }
}

const fn steps(key: &'static str, name: &'static str, min: f32, max: f32, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Steps, hint }
}

/// What each layer does with its source, by [`Layer::values`] index.
pub const LAYER_SPECS: [Spec; LAYER_PARAMS] = [
    linear("level", "Level", -60.0, 12.0, 0.0, 1, "dB", "Loudness of this layer."),
    percent("pan", "Pan", -1.0, 1.0, 0.0, "Places this layer between left and right."),
    linear("tune", "Tune", -36.0, 36.0, 0.0, 1, "st", "Pitch in semitones; a sample tuned up also plays shorter."),
    linear("fine", "Fine", -100.0, 100.0, 0.0, 0, "ct", "Fine pitch, in cents."),
    linear("delay", "Delay", 0.0, 200.0, 0.0, 1, "ms", "Starts this layer late: for flams, or to line up the attacks of stacked layers."),
    steps("vel_lo", "Velocity low", 1.0, 127.0, 1.0, "Softest velocity this layer plays at."),
    steps("vel_hi", "Velocity high", 1.0, 127.0, 127.0, "Hardest velocity this layer plays at."),
    percent("vel_level", "Velocity to level", 0.0, 1.0, 0.8, "How much quieter soft hits are; 0 plays every hit at full level."),
    percent("vel_tone", "Velocity to tone", 0.0, 1.0, 0.0, "How much darker soft hits are: the filter closes, or the top end rolls off."),
    choice("filter", "Filter", &FILTER_TYPES, 0, "Low-pass darkens, high-pass thins, band-pass keeps a band around the cutoff."),
    log("cutoff", "Cutoff", 20.0, 20_000.0, 1000.0, 0, "Hz", "Filter frequency."),
    percent("resonance", "Resonance", 0.0, 1.0, 0.0, "Emphasis at the cutoff; high values ring like a tuned drum."),
    linear("filter_env", "Filter envelope", -6.0, 6.0, 0.0, 1, "oct", "How far the cutoff jumps at the hit, in octaves, before it falls back."),
    log("filter_decay", "Filter decay", 5.0, 2000.0, 150.0, 0, "ms", "How long the cutoff takes to fall back after the hit."),
    log("attack", "Attack", 0.1, 500.0, 0.1, 1, "ms", "Fade-in time; the minimum starts at once and keeps the full click of the hit."),
    log("hold", "Hold", 0.1, 1000.0, 0.1, 1, "ms", "Time at full level before the decay starts."),
    log("decay", "Decay", 5.0, 10_000.0, 10_000.0, 0, "ms", "Time to fade to silence after the hold; the maximum lets the sound play out."),
    percent("curve", "Curve", 0.0, 1.0, 0.5, "Shape of the decay and release: a straight fade, or a natural exponential fall."),
    linear("pitch_env", "Pitch envelope", -24.0, 24.0, 0.0, 1, "st", "Pitch jump at the hit, in semitones, falling back to the note (samples only)."),
    log("pitch_decay", "Pitch decay", 5.0, 1000.0, 60.0, 0, "ms", "How fast the pitch falls back after the hit (samples only)."),
    toggle("reverse", "Reverse", "Plays the sample backwards (samples only)."),
    toggle("gate", "Gate", "Off: the sample plays through. On: releasing the key fades it out (samples only)."),
    log("release", "Release", 5.0, 2000.0, 100.0, 0, "ms", "Fade-out after the key is released, when Gate is on (samples only)."),
    percent("drive", "Drive", 0.0, 1.0, 0.0, "Soft saturation of this layer: thicker, louder tails and rounder peaks."),
];

/// What each pad does with the sum of its layers, by [`Pad::values`] index.
pub const PAD_SPECS: [Spec; PAD_PARAMS] = [
    linear("level", "Level", -60.0, 12.0, 0.0, 1, "dB", "Loudness of the pad."),
    percent("pan", "Pan", -1.0, 1.0, 0.0, "Places the pad between left and right."),
    linear("tune", "Tune", -24.0, 24.0, 0.0, 1, "st", "Pitch of every layer, in semitones."),
    Spec {
        key: "decay",
        name: "Decay",
        min: 0.1,
        max: 4.0,
        default: 1.0,
        shape: Shape::LogPercent,
        hint: "Shortens or stretches the decay of every layer.",
    },
    percent("drive", "Drive", 0.0, 1.0, 0.0, "Soft saturation of the whole pad."),
    percent("tone", "Tone", -1.0, 1.0, 0.0, "Tilts the pad darker (down) or brighter (up)."),
    percent("send", "Room", 0.0, 1.0, 0.5, "How much of the pad goes to the room."),
    choice("mode", "Layers", &LAYER_MODES, 0, "Which of the layers matching the velocity play: all, each in turn, or one at random."),
    choice("voices", "Voices", &VOICE_MODES, 1, "Mono: a new hit cuts the one still ringing. Poly: hits ring over each other."),
    steps("cut", "Cut", 0.0, CHOKE_GROUPS as f32, 0.0, "Hitting this pad silences the pads cut by this group (0: none)."),
    steps("cut_by", "Cut by", 0.0, CHOKE_GROUPS as f32, 0.0, "Pads cutting this group silence this pad (0: none): an open hat cut by the closed one."),
    steps("output", "Output", 1.0, OUTPUTS as f32, 1.0, "Output bus; 1 is the main output, with the room and the bus processing."),
    steps("link", "Link", 0.0, PADS as f32, 0.0, "Hitting this pad also hits the pad with this number (0: none), to stack pads."),
    percent("vel_curve", "Velocity curve", -1.0, 1.0, 0.0, "Velocity response: soft makes gentle hits louder, hard needs harder hits."),
];

/// Layer spec indices, checked against [`LAYER_SPECS`] by the tests.
pub(crate) mod lp {
    pub const LEVEL: usize = 0;
    pub const PAN: usize = 1;
    pub const TUNE: usize = 2;
    pub const FINE: usize = 3;
    pub const DELAY: usize = 4;
    pub const VEL_LO: usize = 5;
    pub const VEL_HI: usize = 6;
    pub const VEL_LEVEL: usize = 7;
    pub const VEL_TONE: usize = 8;
    pub const FILTER: usize = 9;
    pub const CUTOFF: usize = 10;
    pub const RESONANCE: usize = 11;
    pub const FILTER_ENV: usize = 12;
    pub const FILTER_DECAY: usize = 13;
    pub const ATTACK: usize = 14;
    pub const HOLD: usize = 15;
    pub const DECAY: usize = 16;
    pub const CURVE: usize = 17;
    pub const PITCH_ENV: usize = 18;
    pub const PITCH_DECAY: usize = 19;
    pub const REVERSE: usize = 20;
    pub const GATE: usize = 21;
    pub const RELEASE: usize = 22;
    pub const DRIVE: usize = 23;
}

/// Pad spec indices, checked against [`PAD_SPECS`] by the tests.
pub(crate) mod pp {
    pub const LEVEL: usize = 0;
    pub const PAN: usize = 1;
    pub const TUNE: usize = 2;
    pub const DECAY: usize = 3;
    pub const DRIVE: usize = 4;
    pub const TONE: usize = 5;
    pub const SEND: usize = 6;
    pub const MODE: usize = 7;
    pub const VOICES: usize = 8;
    pub const CUT: usize = 9;
    pub const CUT_BY: usize = 10;
    pub const OUTPUT: usize = 11;
    pub const LINK: usize = 12;
    pub const VEL_CURVE: usize = 13;
}

fn defaults<const N: usize>(specs: &[Spec; N]) -> [f32; N] {
    specs.map(|s| s.default)
}

fn index_of(specs: &[Spec], key: &str) -> Option<usize> {
    specs.iter().position(|s| s.key == key)
}

fn sanitized<const N: usize>(specs: &[Spec; N], values: &[f32; N]) -> [f32; N] {
    std::array::from_fn(|i| specs[i].sanitize(values[i]))
}

/// Index of the layer parameter `key` in [`LAYER_SPECS`].
pub fn layer_index(key: &str) -> Option<usize> {
    index_of(&LAYER_SPECS, key)
}

/// Index of the pad parameter `key` in [`PAD_SPECS`].
pub fn pad_index(key: &str) -> Option<usize> {
    index_of(&PAD_SPECS, key)
}

// ---- sources ------------------------------------------------------------------------------

/// What a layer plays.
#[derive(Clone)]
pub enum Source {
    Synth(Sound),
    /// `data` is None while the file is loading or missing (the layer is then silent).
    /// `start..end` in frames of the sample; `end == u32::MAX` means to its end. This is how one
    /// loop is cut over several pads.
    Sample { data: Option<Arc<SampleData>>, start: u32, end: u32 },
}

impl Source {
    /// The whole of a file.
    pub fn file(data: Option<Arc<SampleData>>) -> Self {
        Source::Sample { data, start: 0, end: u32::MAX }
    }

    /// Frames `start..end` of a file.
    pub fn slice(data: Option<Arc<SampleData>>, start: u32, end: u32) -> Self {
        Source::Sample { data, start, end }
    }

    pub fn is_synth(&self) -> bool {
        matches!(self, Source::Synth(_))
    }

    /// The frames of the sample this source plays, clamped to the data; None for synth sources,
    /// missing data and empty slices.
    pub fn frames(&self) -> Option<Range<usize>> {
        let Source::Sample { data: Some(data), start, end } = self else { return None };
        let frames = data.frames();
        let start = (*start as usize).min(frames);
        let end = if *end == u32::MAX { frames } else { (*end as usize).min(frames) };
        (end > start).then_some(start..end)
    }
}

/// Synth sources are equal when their sounds are; sample sources when they play the same frames
/// of the same data (the same `Arc`, not equal contents).
impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Source::Synth(a), Source::Synth(b)) => a == b,
            (Source::Sample { data: a, start: s1, end: e1 }, Source::Sample { data: b, start: s2, end: e2 }) => {
                let same = match (a, b) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                };
                same && s1 == s2 && e1 == e2
            }
            _ => false,
        }
    }
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Source::Synth(sound) => f.debug_tuple("Synth").field(sound).finish(),
            Source::Sample { data, start, end } => f
                .debug_struct("Sample")
                .field("frames", &data.as_ref().map(|d| d.frames()))
                .field("start", start)
                .field("end", end)
                .finish(),
        }
    }
}

// ---- layers -------------------------------------------------------------------------------

/// One sound of a pad: a source and how it is played.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub source: Source,
    /// By [`LAYER_SPECS`] index, in plain units.
    pub values: [f32; LAYER_PARAMS],
    /// A muted layer is never chosen and does not sound.
    pub mute: bool,
}

impl Layer {
    /// `source` with every parameter at its default.
    pub fn new(source: Source) -> Self {
        Self { source, values: defaults(&LAYER_SPECS), mute: false }
    }

    /// A synthesized drum.
    pub fn synth(sound: Sound) -> Self {
        Self::new(Source::Synth(sound))
    }

    /// The whole of a sample.
    pub fn sample(data: Arc<SampleData>) -> Self {
        Self::new(Source::file(Some(data)))
    }

    /// The same layer with parameter `key` set to `value` (sanitised). Unknown keys are ignored.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        if let Some(i) = layer_index(key) {
            self.values[i] = LAYER_SPECS[i].sanitize(value);
        }
        self
    }

    /// Value of parameter `key`; 0 for unknown keys.
    pub fn get(&self, key: &str) -> f32 {
        layer_index(key).map_or(0.0, |i| self.values[i])
    }

    /// The same layer with every value in range (a synth sound's too).
    pub fn sanitized(&self) -> Self {
        let source = match &self.source {
            Source::Synth(sound) => Source::Synth(sound.sanitized()),
            other => other.clone(),
        };
        Self { source, values: sanitized(&LAYER_SPECS, &self.values), mute: self.mute }
    }
}

/// An empty sample layer: silent until a file is put in it.
impl Default for Layer {
    fn default() -> Self {
        Self::new(Source::file(None))
    }
}

// ---- pads ---------------------------------------------------------------------------------

/// One pad: its layers and how their sum is processed and routed.
#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    pub layers: [Option<Layer>; LAYERS],
    /// By [`PAD_SPECS`] index, in plain units.
    pub values: [f32; PAD_PARAMS],
}

impl Pad {
    /// No layers, every parameter at its default.
    pub fn new() -> Self {
        Self { layers: [const { None }; LAYERS], values: defaults(&PAD_SPECS) }
    }

    /// The same pad with `layer` in its first free slot; ignored when all slots are taken.
    pub fn with_layer(mut self, layer: Layer) -> Self {
        if let Some(slot) = self.layers.iter_mut().find(|l| l.is_none()) {
            *slot = Some(layer);
        }
        self
    }

    /// The same pad with parameter `key` set to `value` (sanitised). Unknown keys are ignored.
    pub fn with(mut self, key: &str, value: f32) -> Self {
        if let Some(i) = pad_index(key) {
            self.values[i] = PAD_SPECS[i].sanitize(value);
        }
        self
    }

    /// Value of parameter `key`; 0 for unknown keys.
    pub fn get(&self, key: &str) -> f32 {
        pad_index(key).map_or(0.0, |i| self.values[i])
    }

    /// The same pad with every value in range, its layers' too.
    pub fn sanitized(&self) -> Self {
        Self {
            layers: std::array::from_fn(|i| self.layers[i].as_ref().map(Layer::sanitized)),
            values: sanitized(&PAD_SPECS, &self.values),
        }
    }

    /// Whether the pad has no layers.
    pub fn is_empty(&self) -> bool {
        self.layers.iter().all(Option::is_none)
    }
}

impl Default for Pad {
    fn default() -> Self {
        Self::new()
    }
}

// ---- kits ---------------------------------------------------------------------------------

/// Every pad. Built off the audio thread, handed to the engine as an `Arc<Kit>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Kit {
    /// Bank A is pads 0..16, bank B 16..32, and so on.
    pub pads: [Pad; PADS],
}

impl Kit {
    /// Every pad empty.
    pub fn new() -> Self {
        Self { pads: std::array::from_fn(|_| Pad::new()) }
    }

    /// The same kit with `pad` at `index`; out-of-range indices are ignored.
    pub fn with_pad(mut self, index: usize, pad: Pad) -> Self {
        if let Some(slot) = self.pads.get_mut(index) {
            *slot = pad;
        }
        self
    }

    /// The same kit with every value in range.
    pub fn sanitized(&self) -> Self {
        Self { pads: std::array::from_fn(|i| self.pads[i].sanitized()) }
    }
}

impl Default for Kit {
    fn default() -> Self {
        Self::new()
    }
}

// ---- factory ------------------------------------------------------------------------------

/// Pads of the factory kit in bank A, in [`drum_synth::factory_kit`] order.
pub(crate) mod factory_pads {
    pub const CLOSED_HAT: usize = 6;
    pub const PEDAL_HAT: usize = 8;
    pub const OPEN_HAT: usize = 10;
}

/// Names of the factory kit's pads in bank A.
pub fn factory_pad_names() -> [&'static str; BANK_PADS] {
    drum_synth::factory_kit().map(|(name, _)| name)
}

/// The sixteen synthesized drums of [`drum_synth::factory_kit`] on bank A, one layer each,
/// balanced, panned as seen from the drum stool and sent to the room by taste; the hats share a
/// choke group. The other banks are empty.
pub fn factory_kit() -> Kit {
    use factory_pads::*;
    // Per pad, in drum_synth::factory_kit order: level (dB), pan, room send. Each model peaks
    // near -6 dBFS at full velocity; hats and cymbals sit under the kick and snare, and panned
    // toms lose what the pan law adds.
    const MIX: [(f32, f32, f32); BANK_PADS] = [
        (0.0, 0.0, 0.25),    // kick
        (-3.0, 0.0, 0.5),    // side stick
        (0.0, 0.0, 0.6),     // snare
        (-2.0, 0.05, 0.55),  // clap
        (-1.0, 0.0, 0.6),    // snare 2
        (-2.0, 0.4, 0.55),   // floor tom
        (-7.0, -0.3, 0.3),   // closed hat
        (-2.0, 0.3, 0.55),   // floor tom 2
        (-8.0, -0.3, 0.3),   // pedal hat
        (-1.5, 0.15, 0.55),  // low tom
        (-6.0, -0.3, 0.35),  // open hat
        (-1.0, 0.0, 0.55),   // mid tom
        (-1.5, -0.15, 0.55), // high-mid tom
        (-6.0, -0.4, 0.45),  // crash
        (-2.0, -0.3, 0.55),  // high tom
        (-7.0, 0.4, 0.4),    // ride
    ];
    let mut kit = Kit::new();
    for (i, (_, sound)) in drum_synth::factory_kit().into_iter().enumerate() {
        // The model's own velocity response sets loudness and brightness.
        let layer = Layer::synth(sound).with("vel_level", 1.0);
        let (level, pan, send) = MIX[i];
        let mut pad = Pad::new().with_layer(layer).with("level", level).with("pan", pan).with("send", send);
        if matches!(i, CLOSED_HAT | PEDAL_HAT | OPEN_HAT) {
            pad = pad.with("cut", 1.0).with("cut_by", 1.0);
        }
        kit.pads[i] = pad;
    }
    kit
}

#[cfg(test)]
mod tests {
    use super::*;
    use drum_synth::Model;

    fn check_table(name: &str, specs: &[Spec]) {
        for (i, spec) in specs.iter().enumerate() {
            let at = format!("{name}.{}", spec.key);
            assert!(specs[..i].iter().all(|s| s.key != spec.key && s.name != spec.name), "{at}");
            assert!(spec.min < spec.max, "{at}");
            assert!((spec.min..=spec.max).contains(&spec.default), "{at}");
            assert_eq!(spec.sanitize(spec.default), spec.default, "{at}");
            assert!(!spec.hint.is_empty() && spec.hint.len() <= 110 && spec.hint.ends_with('.'), "{at}");
            assert!(spec.key.chars().all(|c| c.is_ascii_lowercase() || c == '_'), "{at}");
            if matches!(spec.shape, Shape::Log { .. } | Shape::LogPercent) {
                assert!(spec.min > 0.0, "{at}");
            }
            if let Shape::Choice(labels) = spec.shape {
                assert_eq!((spec.min, spec.max), (0.0, (labels.len() - 1) as f32), "{at}");
            }
            // Values survive their text and control positions.
            for k in 0..=20 {
                let v = spec.from_normalized(k as f32 / 20.0);
                let back = spec.parse(&spec.text(v)).unwrap_or_else(|| panic!("{at}: {}", spec.text(v)));
                let tolerance = match spec.shape {
                    Shape::Linear { decimals, .. } | Shape::Log { decimals, .. } => 0.51 * 10f32.powi(-i32::from(decimals)),
                    Shape::Percent | Shape::LogPercent => 0.0051,
                    _ => 0.0,
                };
                assert!((back - v).abs() <= tolerance, "{at}: {v} -> {back}");
            }
        }
    }

    #[test]
    fn specs_are_uniquely_keyed_with_defaults_in_range_and_short_hints() {
        check_table("layer", &LAYER_SPECS);
        check_table("pad", &PAD_SPECS);
        assert_eq!(layer_index("nope"), None);
        assert_eq!(pad_index("nope"), None);
    }

    #[test]
    fn the_spec_indices_name_the_right_specs() {
        let layer = [
            (lp::LEVEL, "level"),
            (lp::PAN, "pan"),
            (lp::TUNE, "tune"),
            (lp::FINE, "fine"),
            (lp::DELAY, "delay"),
            (lp::VEL_LO, "vel_lo"),
            (lp::VEL_HI, "vel_hi"),
            (lp::VEL_LEVEL, "vel_level"),
            (lp::VEL_TONE, "vel_tone"),
            (lp::FILTER, "filter"),
            (lp::CUTOFF, "cutoff"),
            (lp::RESONANCE, "resonance"),
            (lp::FILTER_ENV, "filter_env"),
            (lp::FILTER_DECAY, "filter_decay"),
            (lp::ATTACK, "attack"),
            (lp::HOLD, "hold"),
            (lp::DECAY, "decay"),
            (lp::CURVE, "curve"),
            (lp::PITCH_ENV, "pitch_env"),
            (lp::PITCH_DECAY, "pitch_decay"),
            (lp::REVERSE, "reverse"),
            (lp::GATE, "gate"),
            (lp::RELEASE, "release"),
            (lp::DRIVE, "drive"),
        ];
        assert_eq!(layer.len(), LAYER_PARAMS);
        for (i, key) in layer {
            assert_eq!(LAYER_SPECS[i].key, key);
        }
        let pad = [
            (pp::LEVEL, "level"),
            (pp::PAN, "pan"),
            (pp::TUNE, "tune"),
            (pp::DECAY, "decay"),
            (pp::DRIVE, "drive"),
            (pp::TONE, "tone"),
            (pp::SEND, "send"),
            (pp::MODE, "mode"),
            (pp::VOICES, "voices"),
            (pp::CUT, "cut"),
            (pp::CUT_BY, "cut_by"),
            (pp::OUTPUT, "output"),
            (pp::LINK, "link"),
            (pp::VEL_CURVE, "vel_curve"),
        ];
        assert_eq!(pad.len(), PAD_PARAMS);
        for (i, key) in pad {
            assert_eq!(PAD_SPECS[i].key, key);
        }
    }

    #[test]
    fn layers_and_pads_are_built_and_read_by_key() {
        let layer = Layer::synth(Sound::new(Model::Snare)).with("level", 99.0).with("pan", f32::NAN).with("nope", 1.0);
        assert_eq!(layer.get("level"), 12.0);
        assert_eq!(layer.get("pan"), 0.0);
        assert_eq!(layer.get("decay"), 10_000.0);
        assert_eq!(layer.get("nope"), 0.0);
        assert!(layer.source.is_synth() && !layer.mute);
        let mut wild = layer.clone();
        wild.values = [f32::NAN; LAYER_PARAMS];
        wild.values[lp::VEL_LO] = 300.2;
        let clean = wild.sanitized();
        assert_eq!(clean.values[lp::VEL_LO], 127.0);
        assert_eq!(clean.values[lp::LEVEL], 0.0);
        assert_eq!(clean, clean.sanitized());

        let pad = Pad::new().with("cut", 3.4).with("output", 40.0).with_layer(layer.clone());
        assert_eq!((pad.get("cut"), pad.get("output"), pad.get("voices")), (3.0, 16.0, 1.0));
        assert!(pad.layers[0].is_some() && pad.layers[1].is_none() && !pad.is_empty());
        let full = (0..10).fold(Pad::new(), |p, _| p.with_layer(Layer::default()));
        assert!(full.layers.iter().all(Option::is_some));
        assert!(Pad::default().is_empty());
        let kit = Kit::new().with_pad(5, pad.clone()).with_pad(PADS, pad.clone());
        assert_eq!(kit.pads[5], pad);
        assert_eq!(kit, kit.sanitized());
    }

    #[test]
    fn sources_clamp_their_frames_and_compare_by_data() {
        let data = Arc::new(SampleData::new(vec![vec![0.0; 100]], 48_000.0));
        assert_eq!(Source::file(Some(data.clone())).frames(), Some(0..100));
        assert_eq!(Source::slice(Some(data.clone()), 20, 50).frames(), Some(20..50));
        assert_eq!(Source::slice(Some(data.clone()), 20, 500).frames(), Some(20..100));
        assert_eq!(Source::slice(Some(data.clone()), 60, 50).frames(), None);
        assert_eq!(Source::file(None).frames(), None);
        assert_eq!(Source::Synth(Sound::new(Model::Kick)).frames(), None);
        let copy = Arc::new(SampleData::new(vec![vec![0.0; 100]], 48_000.0));
        assert_eq!(Source::file(Some(data.clone())), Source::file(Some(data.clone())));
        assert_ne!(Source::file(Some(data.clone())), Source::file(Some(copy)));
        assert_ne!(Source::file(Some(data)), Source::file(None));
        assert_eq!(Layer::default().source, Source::file(None));
    }

    #[test]
    fn the_factory_kit_has_sixteen_named_synth_pads_on_bank_a_and_the_hats_choke() {
        let kit = factory_kit();
        let names = factory_pad_names();
        for (i, name) in names.iter().enumerate() {
            assert!(!name.is_empty() && !names[..i].contains(name), "{name}");
            let pad = &kit.pads[i];
            assert!(matches!(&pad.layers[0], Some(l) if l.source.is_synth() && !l.mute), "{name}");
            assert!(pad.layers[1..].iter().all(Option::is_none), "{name}");
            assert_eq!(*pad, pad.sanitized(), "{name}");
        }
        assert!(kit.pads[BANK_PADS..].iter().all(Pad::is_empty));
        let pad = |name: &str| &kit.pads[names.iter().position(|n| *n == name).unwrap()];
        let open = pad("Open hat");
        assert_ne!(open.get("cut_by"), 0.0);
        for name in ["Closed hat", "Pedal hat"] {
            assert_eq!(pad(name).get("cut"), open.get("cut_by"), "{name} cuts the open hat");
        }
        for (i, p) in kit.pads[..BANK_PADS].iter().enumerate() {
            if !names[i].ends_with("hat") {
                assert_eq!((p.get("cut"), p.get("cut_by")), (0.0, 0.0), "{}", names[i]);
            }
        }
    }
}
