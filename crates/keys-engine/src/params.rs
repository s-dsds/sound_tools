//! Every parameter, as one flat table made of blocks.
//!
//! A parameter's index is `BLOCK.at(offset)`, for example `TINE.at(tine::GAP)`. Indices may change
//! between versions; ids and keys may not. New parameters go at the end of their block.

use dsp_kit::spec::{Shape, Spec};
use std::sync::LazyLock;

const fn pct(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default, shape: Shape::Percent, hint }
}
const fn bi(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: -1.0, max: 1.0, default, shape: Shape::Percent, hint }
}
const fn on(key: &'static str, name: &'static str, default: bool, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default: default as u8 as f32, shape: Shape::Toggle, hint }
}
const fn pick(key: &'static str, name: &'static str, labels: &'static [&'static str], default: usize, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: (labels.len() - 1) as f32, default: default as f32, shape: Shape::Choice(labels), hint }
}
const fn lin(key: &'static str, name: &'static str, [min, max, default]: [f32; 3], unit: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Linear { decimals: 1, unit }, hint }
}
const fn log(key: &'static str, name: &'static str, [min, max, default]: [f32; 3], unit: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Log { decimals: 2, unit }, hint }
}

/// Offsets inside a block, in table order.
macro_rules! offsets {
    ($($name:ident),+ $(,)?) => { offsets!(@ 0usize; $($name),+); };
    (@ $n:expr; $name:ident $(, $rest:ident)*) => { pub const $name: usize = $n; offsets!(@ $n + 1; $($rest),*); };
    (@ $n:expr;) => { pub const COUNT: usize = $n; };
}

/// The keyboard as a whole.
pub mod keys {
    use super::*;
    offsets!(MODEL, HARDNESS, DYNAMICS, DECAY, RELEASE, NOISE, AGE, PEDAL);
    pub const MODELS: [&str; 3] = ["Tine piano", "Reed piano", "Struck strings"];
    pub const SPECS: [Spec; COUNT] = [
        pick("model", "Instrument", &MODELS, 0, "Struck tines, struck reeds, or strings struck and held by rubber tips."),
        pct("hardness", "Hammer", 0.5, "Soft tips stay longer and round the sound off; hard ones ring the overtones."),
        pct("dynamics", "Dynamics", 0.85, "How much the touch changes how hard it is hit. 0 %: always the same."),
        log("decay", "Decay", [0.1, 4.0, 1.0], "x", "How long it rings while the key is held."),
        log("release", "Release", [0.2, 8.0, 1.0], "x", "How long the damper takes after the key: tight felt or worn."),
        pct("noise", "Key noise", 0.3, "Hammers, dampers and keys, as the pickups hear them."),
        pct("age", "Age", 0.25, "How unevenly the keys are set up. 0 %: straight from the workshop."),
        pct("pedal", "Sustain pedal", 0.0, "Lifts the dampers. Half way they still brush."),
    ];
}

pub mod tine {
    use super::*;
    offsets!(GAP, HEIGHT, BELL, BAR);
    pub const SPECS: [Spec; COUNT] = [
        pct("gap", "Pickup distance", 0.5, "Close barks, far is round and soft."),
        bi("height", "Pickup height", 0.3, "In the middle the octave sings, off to a side the note itself."),
        pct("bell", "Bell", 0.4, "Moves the hammer toward the root of the tine: more of the chime on top."),
        pct("bar", "Tone bar", 0.5, "The heavy half of the fork: it feeds the tine and lets it bloom."),
    ];
}

pub mod reed {
    use super::*;
    offsets!(GAP, HEIGHT, DRIVE);
    pub const SPECS: [Spec; COUNT] = [
        pct("gap", "Slot width", 0.4, "A tight slot bites, a wide one is smooth."),
        bi("height", "Reed height", 0.33, "Level with the plate it is hollow, to a side it is full."),
        pct("drive", "Drive", 0.0, "How much further a firm blow swings the reed through its slot: it barks when hit and stays round when stroked."),
    ];
}

pub mod strings {
    use super::*;
    offsets!(PICKUP, BRILLIANT, TREBLE, MEDIUM, SOFT, MUTE);
    /// The lower pickup sits near the tips, the upper one near the bridge.
    pub const PICKUPS: [&str; 4] = ["Lower", "Upper", "Both", "Out of phase"];
    pub const SPECS: [Spec; COUNT] = [
        pick("pickup", "Pickups", &PICKUPS, 0, "Lower: warm. Upper: bright. Both: full. Out of phase: thin and hollow."),
        on("brilliant", "Brilliant", true, "Only the wiry top."),
        on("treble", "Treble", true, "Less bass."),
        on("medium", "Medium", true, "The middle, without the wire."),
        on("soft", "Soft", false, "Only the bottom. With all four off nothing is filtered."),
        pct("mute", "Mute", 0.0, "Slides foam against the strings."),
    ];
}

/// The preamp and the speaker.
pub mod amp {
    use super::*;
    offsets!(ON, DRIVE, BASS, TREBLE, SPEAKER);
    pub const SPEAKERS: [&str; 4] = ["Off", "Small open", "Two twelves", "Four tens"];
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", true, "Turns the preamp on."),
        pct("drive", "Drive", 0.15, "Pushes it: warm, then growling. Loudness is kept about even."),
        lin("bass", "Bass", [-15.0, 15.0, 0.0], "dB", "Low shelf."),
        lin("treble", "Treble", [-15.0, 15.0, 0.0], "dB", "High shelf."),
        pick("speaker", "Speaker", &SPEAKERS, 0, "Off: straight from the preamp."),
    ];
}

pub mod trem {
    use super::*;
    offsets!(ON, RATE, DEPTH, WIDTH);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns the tremolo on."),
        log("rate", "Rate", [0.3, 12.0, 5.0], "Hz", "Swings per second."),
        pct("depth", "Depth", 0.5, "How far down it goes."),
        pct("width", "Width", 1.0, "0 %: the loudness swings. 100 %: it wanders from side to side."),
    ];
}

pub mod master {
    use super::*;
    offsets!(VOLUME, TUNE, BEND);
    pub const SPECS: [Spec; COUNT] = [
        Spec {
            key: "volume", name: "Volume", min: -60.0, max: 12.0, default: -10.5,
            shape: Shape::Linear { decimals: 1, unit: "dB" }, hint: "Loudness. All the way down is silence.",
        },
        Spec {
            key: "tune", name: "Tune", min: -12.0, max: 12.0, default: 0.0,
            shape: Shape::Linear { decimals: 2, unit: "st" }, hint: "Pitch of everything, in semitones.",
        },
        Spec { key: "bend", name: "Bend range", min: 0.0, max: 24.0, default: 2.0, shape: Shape::Steps, hint: "Semitones of the pitch wheel." },
    ];
}

/// A run of parameters that belong together.
#[derive(Debug)]
pub struct Block {
    /// Key prefix ("tine").
    pub key: &'static str,
    pub name: &'static str,
    pub specs: &'static [Spec],
    /// Index of the first parameter.
    pub first: usize,
    /// Host id of the first parameter; each block has 100 ids to grow into.
    pub id: u32,
}

impl Block {
    /// Index in the table of the parameter at `offset`.
    pub const fn at(&self, offset: usize) -> usize {
        self.first + offset
    }
}

pub static KEYS: Block = Block { key: "keys", name: "Keys", specs: &keys::SPECS, first: 0, id: 1000 };
pub static TINE: Block = Block { key: "tine", name: "Tine", specs: &tine::SPECS, first: KEYS.first + keys::COUNT, id: 1100 };
pub static REED: Block = Block { key: "reed", name: "Reed", specs: &reed::SPECS, first: TINE.first + tine::COUNT, id: 1200 };
pub static STRINGS: Block = Block { key: "strings", name: "Strings", specs: &strings::SPECS, first: REED.first + reed::COUNT, id: 1300 };
pub static AMP: Block = Block { key: "amp", name: "Preamp", specs: &amp::SPECS, first: STRINGS.first + strings::COUNT, id: 1400 };
pub static TREM: Block = Block { key: "trem", name: "Tremolo", specs: &trem::SPECS, first: AMP.first + amp::COUNT, id: 1500 };
pub static MASTER: Block = Block { key: "master", name: "Master", specs: &master::SPECS, first: TREM.first + trem::COUNT, id: 1600 };
/// Every block, in table order.
pub static BLOCKS: [&Block; 7] = [&KEYS, &TINE, &REED, &STRINGS, &AMP, &TREM, &MASTER];
/// Number of parameters.
pub const PARAMS: usize = keys::COUNT + tine::COUNT + reed::COUNT + strings::COUNT + amp::COUNT + trem::COUNT + master::COUNT;

/// One row of the table.
#[derive(Debug)]
pub struct Param {
    /// Stable host id.
    pub id: u32,
    /// Stable saved-state key: "tine_gap", "master_volume".
    pub key: String,
    /// Full name for the host: "Tine Pickup distance".
    pub name: String,
    pub spec: Spec,
    pub block: &'static Block,
}

static TABLE: LazyLock<Vec<Param>> = LazyLock::new(|| {
    BLOCKS
        .iter()
        .flat_map(|block| {
            block.specs.iter().enumerate().map(|(i, spec)| Param {
                id: block.id + i as u32,
                key: format!("{}_{}", block.key, spec.key),
                name: if block.key == "keys" { spec.name.to_owned() } else { format!("{} {}", block.name, spec.name) },
                spec: *spec,
                block,
            })
        })
        .collect()
});

/// The whole table. Built on first use: call it once off the audio thread before audio starts.
pub fn table() -> &'static [Param] {
    &TABLE
}

pub fn index_of(key: &str) -> Option<usize> {
    table().iter().position(|p| p.key == key)
}

/// Plain values of every parameter.
pub type Values = [f32; PARAMS];

pub fn defaults() -> Values {
    std::array::from_fn(|i| table()[i].spec.default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_table_is_consistent() {
        let t = table();
        assert_eq!(t.len(), PARAMS);
        assert_eq!(t.iter().map(|p| p.id).collect::<HashSet<_>>().len(), PARAMS, "ids are unique");
        assert_eq!(t.iter().map(|p| &p.key).collect::<HashSet<_>>().len(), PARAMS, "keys are unique");
        for pair in BLOCKS.windows(2) {
            assert_eq!(pair[0].first + pair[0].specs.len(), pair[1].first, "{}", pair[1].key);
        }
        for p in t {
            let s = &p.spec;
            assert!(s.min < s.max && s.sanitize(s.default) == s.default, "{}", p.key);
            assert!(!matches!(s.shape, Shape::Log { .. }) || s.min > 0.0, "{}", p.key);
        }
        assert_eq!(t[STRINGS.at(strings::MUTE)].key, "strings_mute");
        assert_eq!(t[MASTER.at(master::VOLUME)].name, "Master Volume");
        assert_eq!((t[0].key.as_str(), t[0].id), ("keys_model", 1000));
    }
}
