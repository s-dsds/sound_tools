//! The parameters a host automates: what they are called, their ranges, and what they do to the
//! engine ([`Controls`]).
//!
//! They work on top of the instrument: with every one at its default the instrument is as it was
//! built, except that the filter, the short envelopes and the note settings live only here. Four trims
//! for each layer are added to the layer's own settings.

use crate::envelope::Adsr;
use crate::filter::{Filter, FilterKind, MAX_CUTOFF, MAX_DRIVE, MAX_OCTAVES, MIN_CUTOFF};
use crate::instrument::{LAYERS, MAX_GAIN, MAX_LEVEL, MIN_LEVEL};
use dsp_kit::spec::{Shape, Spec};

pub const VOLUME: usize = 0;
pub const PAN: usize = 1;
pub const TUNE: usize = 2;
pub const GAIN: usize = 3;
pub const OFFSET: usize = 4;
pub const REVERSE: usize = 5;
pub const STRETCH: usize = 6;
pub const FILTER: usize = 7;
pub const CUTOFF: usize = 8;
pub const RESONANCE: usize = 9;
pub const FILTER_DRIVE: usize = 10;
pub const FILTER_ENV: usize = 11;
pub const FILTER_VELOCITY: usize = 12;
pub const FILTER_KEY: usize = 13;
pub const ATTACK: usize = 14;
pub const DECAY: usize = 15;
pub const SUSTAIN: usize = 16;
pub const RELEASE: usize = 17;
pub const VELOCITY: usize = 18;
pub const MOD_ATTACK: usize = 19;
pub const MOD_DECAY: usize = 20;
pub const MOD_PITCH: usize = 21;
pub const NEW_NOTE: usize = 22;
pub const NEW_NOTE_SCOPE: usize = 23;
pub const MONO: usize = 24;
pub const GLIDE: usize = 25;
pub const VOICES: usize = 26;
pub const CYCLE: usize = 27;
/// Parameters before the layers' trims.
pub const MASTER: usize = 28;
/// Trims of each layer, in this order.
pub const TRIMS: usize = 4;
pub const TRIM_GAIN: usize = 0;
pub const TRIM_LEVEL: usize = 1;
pub const TRIM_PAN: usize = 2;
pub const TRIM_TUNE: usize = 3;
/// Every parameter.
pub const COUNT: usize = MASTER + TRIMS * LAYERS;

/// Index of trim `trim` (one of `TRIM_*`) of layer `layer` (from 0).
pub const fn trim_index(layer: usize, trim: usize) -> usize {
    MASTER + layer * TRIMS + trim
}

/// A parameter: its permanent id and its description, whose key names it in saved states.
#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub id: u32,
    pub spec: Spec,
    /// Where a host files it.
    pub module: &'static str,
}

const FILTERS: &[&str] = &["Off", "Low 12", "Low 24", "High 12", "High 24", "Band 12", "Band 24"];
const NEW_NOTES: &[&str] = &["Cut", "Continue", "Note Off", "Fade"];
const SCOPES: &[&str] = &["Key", "Layer", "Channel", "All"];
const MONOS: &[&str] = &["Off", "Retrigger", "Legato"];
const DB: Shape = Shape::Linear { decimals: 1, unit: "dB" };
const MS: Shape = Shape::Log { decimals: 1, unit: "ms" };
const SEMITONES: Shape = Shape::Linear { decimals: 2, unit: "st" };
const OCTAVES: Shape = Shape::Linear { decimals: 1, unit: "oct" };
/// The shortest attack is none.
const NO_ATTACK: f32 = 0.1;

#[allow(clippy::too_many_arguments)]
const fn param(
    id: u32,
    module: &'static str,
    key: &'static str,
    name: &'static str,
    [min, max, default]: [f32; 3],
    shape: Shape,
    hint: &'static str,
) -> Param {
    Param { id, module, spec: Spec { key, name, min, max, default, shape, hint } }
}

macro_rules! table {
    ($($n:literal),*) => {
        /// In the order of the constants above. Ids and keys are permanent; the list grows only at its end.
        pub static PARAMS: [Param; COUNT] = [
            param(1, "", "volume", "Volume", [MIN_LEVEL, MAX_LEVEL, 0.0], DB, "How loud the instrument is, after everything"),
            param(2, "", "pan", "Pan", [-1.0, 1.0, 0.0], Shape::Percent, "Moves every layer to the left or right"),
            param(3, "", "tune", "Tune", [-48.0, 48.0, 0.0], SEMITONES, "Pitch of every layer, heard at once"),
            param(4, "", "gain", "Gain", [-MAX_GAIN, MAX_GAIN, 0.0], DB, "Added to the gain of every layer, into its clipper"),
            param(5, "Next note", "offset", "Offset", [0.0, 1.0, 0.0], Shape::Percent, "Where in the sample or slice the next note starts"),
            param(6, "Next note", "reverse", "Reverse", [0.0, 1.0, 0.0], Shape::Toggle, "Plays the next note the other way round"),
            param(7, "Next note", "stretch", "Stretch", [0.25, 4.0, 1.0], Shape::LogPercent, "How fast the sound goes by, at the same pitch"),
            param(8, "Filter", "filter", "Filter", [0.0, 6.0, 0.0], Shape::Choice(FILTERS), "What the filter lets through, and how steeply"),
            param(9, "Filter", "cutoff", "Cutoff", [MIN_CUTOFF, MAX_CUTOFF, 2000.0], Shape::Log { decimals: 0, unit: "Hz" }, "Where the filter works"),
            param(10, "Filter", "resonance", "Resonance", [0.0, 1.0, 0.2], Shape::Percent, "How much it whistles there"),
            param(11, "Filter", "filter_drive", "Filter Drive", [0.0, MAX_DRIVE, 0.0], DB, "Soft saturation going into the filter"),
            param(12, "Filter", "filter_env", "Env to Cutoff", [-MAX_OCTAVES, MAX_OCTAVES, 0.0], OCTAVES, "How far the short envelope moves the cutoff"),
            param(13, "Filter", "filter_velocity", "Velocity to Cutoff", [-MAX_OCTAVES, MAX_OCTAVES, 0.0], OCTAVES, "How much darker soft notes are"),
            param(14, "Filter", "filter_key", "Key to Cutoff", [-2.0, 2.0, 0.0], Shape::Percent, "How much the cutoff follows the key"),
            param(15, "Envelope", "attack", "Attack", [NO_ATTACK, 10_000.0, NO_ATTACK], MS, "How long a note takes to reach its full level"),
            param(16, "Envelope", "decay", "Decay", [1.0, 20_000.0, 500.0], MS, "How long it takes from there to the sustain level"),
            param(17, "Envelope", "sustain", "Sustain", [0.0, 1.0, 1.0], Shape::Percent, "The level it keeps while the key is down"),
            param(18, "Envelope", "release", "Release", [1.0, 20_000.0, 10.0], MS, "How long it takes to die away once the key is up"),
            param(19, "Envelope", "velocity", "Velocity", [0.0, 1.0, 0.5], Shape::Percent, "How much softer soft notes are: 50 % is in proportion"),
            param(20, "Envelope", "mod_attack", "Mod Attack", [NO_ATTACK, 10_000.0, NO_ATTACK], MS, "Rise of the short envelope for pitch and cutoff"),
            param(21, "Envelope", "mod_decay", "Mod Decay", [1.0, 20_000.0, 150.0], MS, "Fall of the short envelope for pitch and cutoff"),
            param(22, "Envelope", "mod_pitch", "Env to Pitch", [-60.0, 60.0, 0.0], SEMITONES, "How far the short envelope moves the pitch"),
            param(23, "Notes", "new_note", "New Note", [0.0, 3.0, 0.0], Shape::Choice(NEW_NOTES), "What a new note does to the old one"),
            param(24, "Notes", "new_note_scope", "New Note Scope", [0.0, 3.0, 0.0], Shape::Choice(SCOPES), "Which old notes a new one does that to"),
            param(25, "Notes", "mono", "Mono", [0.0, 2.0, 0.0], Shape::Choice(MONOS), "One note at a time"),
            param(26, "Notes", "glide", "Glide", [0.0, 2000.0, 0.0], Shape::Linear { decimals: 0, unit: "ms" }, "How long a mono note slides from the last one"),
            param(27, "Notes", "voices", "Voices", [1.0, 64.0, 64.0], Shape::Steps, "Most sounds at once"),
            param(28, "Next note", "cycle", "Stretch Cycle", [0.1, 10.0, 1.0], Shape::LogPercent, "Length of the stretching cycles, of what the layer says"),
            $(
                param(100 + 10 * ($n - 1), concat!("Layer ", $n), concat!("layer", $n, "_gain"), concat!("Layer ", $n, " Gain"),
                    [-MAX_GAIN, MAX_GAIN, 0.0], DB, "Added to the gain of this layer"),
                param(101 + 10 * ($n - 1), concat!("Layer ", $n), concat!("layer", $n, "_level"), concat!("Layer ", $n, " Level"),
                    [MIN_LEVEL, MAX_LEVEL, 0.0], DB, "Added to the level of this layer"),
                param(102 + 10 * ($n - 1), concat!("Layer ", $n), concat!("layer", $n, "_pan"), concat!("Layer ", $n, " Pan"),
                    [-1.0, 1.0, 0.0], Shape::Percent, "Added to the pan of this layer"),
                param(103 + 10 * ($n - 1), concat!("Layer ", $n), concat!("layer", $n, "_tune"), concat!("Layer ", $n, " Tune"),
                    [-48.0, 48.0, 0.0], SEMITONES, "Added to the tuning of this layer"),
            )*
        ];
    };
}

table!(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);

/// Whether the bottom of a parameter is silence rather than a level.
pub fn is_silent_at_min(index: usize) -> bool {
    index == VOLUME || (index >= MASTER && (index - MASTER) % TRIMS == TRIM_LEVEL)
}

/// Index of the parameter with this key.
pub fn index_of(key: &str) -> Option<usize> {
    PARAMS.iter().position(|p| p.spec.key == key)
}

/// What a new note does to the old one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NewNote {
    /// Stops it at once (within a few milliseconds, so it does not click).
    #[default]
    Cut,
    /// Leaves it playing.
    Continue,
    /// Lets go of its key.
    Off,
    /// Fades it out over the instrument's fade-out.
    Fade,
}

/// Which old notes a new one acts on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// Those on the same key.
    #[default]
    Key,
    /// Those of the same layer, whatever their key: slices of a break that silence each other.
    Layer,
    /// Those on the same MIDI channel, as a track of a tracker.
    Channel,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mono {
    #[default]
    Off,
    /// Each note starts anew.
    Retrigger,
    /// A note played while another is held goes on with its sound at the new pitch.
    Legato,
}

/// A layer's trims.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trim {
    /// Decibels before the clipper.
    pub gain: f32,
    /// Decibels after it; the bottom of the parameter is silence.
    pub level: f32,
    pub pan: f32,
    /// Semitones.
    pub tune: f32,
}

/// What the parameters ask of the engine, in the units of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub volume: f32,
    pub pan: f32,
    pub tune: f32,
    pub gain: f32,
    pub offset: f32,
    pub reverse: bool,
    pub stretch: f32,
    pub cycle: f32,
    pub filter: Filter,
    pub adsr: Adsr,
    pub velocity: f32,
    /// Seconds.
    pub mod_attack: f32,
    pub mod_decay: f32,
    pub mod_pitch: f32,
    pub new_note: NewNote,
    pub scope: Scope,
    pub mono: Mono,
    /// Seconds.
    pub glide: f32,
    pub voices: usize,
    pub trims: [Trim; LAYERS],
}

impl Default for Controls {
    fn default() -> Self {
        Self::read(|i| PARAMS[i].spec.default)
    }
}

impl Controls {
    /// From the parameters' values, by index. They are brought into range here.
    pub fn read(value: impl Fn(usize) -> f32) -> Self {
        let get = |i: usize| PARAMS[i].spec.sanitize(value(i));
        let attack = |i: usize| if get(i) <= NO_ATTACK { 0.0 } else { get(i) * 1e-3 };
        Self {
            volume: get(VOLUME),
            pan: get(PAN),
            tune: get(TUNE),
            gain: get(GAIN),
            offset: get(OFFSET),
            reverse: get(REVERSE) >= 0.5,
            stretch: get(STRETCH),
            cycle: get(CYCLE),
            filter: Filter {
                kind: FilterKind::ALL[get(FILTER) as usize],
                cutoff: get(CUTOFF),
                resonance: get(RESONANCE),
                drive: get(FILTER_DRIVE),
                envelope: get(FILTER_ENV),
                velocity: get(FILTER_VELOCITY),
                key: get(FILTER_KEY),
            },
            adsr: Adsr { attack: attack(ATTACK), decay: get(DECAY) * 1e-3, sustain: get(SUSTAIN), release: get(RELEASE) * 1e-3 },
            velocity: get(VELOCITY),
            mod_attack: attack(MOD_ATTACK),
            mod_decay: get(MOD_DECAY) * 1e-3,
            mod_pitch: get(MOD_PITCH),
            new_note: [NewNote::Cut, NewNote::Continue, NewNote::Off, NewNote::Fade][get(NEW_NOTE) as usize],
            scope: [Scope::Key, Scope::Layer, Scope::Channel, Scope::All][get(NEW_NOTE_SCOPE) as usize],
            mono: [Mono::Off, Mono::Retrigger, Mono::Legato][get(MONO) as usize],
            glide: get(GLIDE) * 1e-3,
            voices: get(VOICES) as usize,
            trims: std::array::from_fn(|layer| {
                let trim = |t| get(trim_index(layer, t));
                Trim { gain: trim(TRIM_GAIN), level: trim(TRIM_LEVEL), pan: trim(TRIM_PAN), tune: trim(TRIM_TUNE) }
            }),
        }
    }

    /// The short envelope for pitch and cutoff `seconds` after the note began, 0 to 1.
    pub fn short_envelope(&self, seconds: f64) -> f64 {
        let attack = f64::from(self.mod_attack);
        if seconds < attack {
            seconds / attack
        } else {
            // Down to a thousandth at the end of the decay.
            (-6.9 * (seconds - attack) / f64::from(self.mod_decay)).exp()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_keys_are_unique_and_defaults_in_range() {
        for (i, p) in PARAMS.iter().enumerate() {
            let s = &p.spec;
            assert!(PARAMS[..i].iter().all(|o| o.id != p.id && o.spec.key != s.key && o.spec.name != s.name), "{}", s.key);
            assert!(s.min < s.max && s.sanitize(s.default) == s.default, "{}", s.key);
        }
        let named = |i: usize| (PARAMS[i].id, PARAMS[i].spec.name);
        assert_eq!([OFFSET, REVERSE, STRETCH].map(named), [(5, "Offset"), (6, "Reverse"), (7, "Stretch")]);
        assert_eq!(named(trim_index(15, TRIM_TUNE)), (253, "Layer 16 Tune"));
        assert_eq!((index_of("cutoff"), index_of("cycle"), index_of("layer2_gain")), (Some(CUTOFF), Some(CYCLE), Some(MASTER + TRIMS)));
        assert_eq!(index_of("nothing"), None);
    }

    #[test]
    fn the_defaults_leave_the_instrument_as_it_is() {
        let c = Controls::default();
        assert_eq!((c.volume, c.gain, c.tune, c.stretch, c.offset, c.reverse), (0.0, 0.0, 0.0, 1.0, 0.0, false));
        assert_eq!((c.adsr.attack, c.adsr.sustain, c.filter.kind, c.voices), (0.0, 1.0, FilterKind::Off, 64));
        assert_eq!((c.new_note, c.scope, c.mono), (NewNote::Cut, Scope::Key, Mono::Off));
    }

    #[test]
    fn the_short_envelope_rises_and_dies_away() {
        let c = Controls { mod_attack: 0.1, mod_decay: 0.2, ..Controls::default() };
        assert!((c.short_envelope(0.05) - 0.5).abs() < 1e-6 && c.short_envelope(0.3) < 0.0011 && c.short_envelope(0.2) > 0.02);
        assert_eq!(Controls::default().short_envelope(0.0), 1.0);
    }
}
