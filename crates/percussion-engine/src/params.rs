//! Every parameter. A set-up is nothing but these values, so whatever can be heard can be automated, saved and drawn
//! from one flat table.
//!
//! Indices are for the running program only. Saved sounds use the keys and hosts use the ids; both are permanent.
//! What changes an instrument itself (tuning, ring, skin, grain, people) counts from the next stroke on it; levels, pans, the
//! room and the volume follow at once.

use dsp_kit::spec::{Shape, Spec};

#[derive(Clone, Copy, Debug)]
pub struct Param {
    /// The host's id: permanent.
    pub id: u32,
    pub spec: Spec,
    /// Where a host files it.
    pub module: &'static str,
}

/// One value per parameter, by index.
pub type Values = [f32; COUNT];

const SEMITONES: Shape = Shape::Linear { decimals: 1, unit: "st" };
const DB: Shape = Shape::Linear { decimals: 1, unit: "dB" };
/// Pan is -1 (left) to 1 (right).
const SIDE: Shape = Shape::Linear { decimals: 2, unit: "" };
/// The volume at this level is shut.
pub const SHUT: f32 = -60.0;

const fn param(id: u32, module: &'static str, spec: Spec) -> Param {
    Param { id, spec, module }
}

const fn spec(key: &'static str, name: &'static str, (min, max): (f32, f32), default: f32, shape: Shape, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape, hint }
}

const fn percent(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    spec(key, name, (0.0, 1.0), default, Shape::Percent, hint)
}

const fn level(key: &'static str, name: &'static str) -> Spec {
    spec(key, name, (-24.0, 12.0), 0.0, DB, "How loud they are.")
}

const fn pan(key: &'static str, name: &'static str, default: f32) -> Spec {
    spec(key, name, (-1.0, 1.0), default, SIDE, "Where they stand: -1 is left, 1 is right. Things of one group keep their distance from each other.")
}

const fn tune(key: &'static str, name: &'static str) -> Spec {
    spec(key, name, (-8.0, 8.0), 0.0, SEMITONES, "How high they sound; 0 is where they sit well.")
}

const fn ring(key: &'static str, name: &'static str, hint: &'static str) -> Spec {
    spec(key, name, (0.4, 2.0), 1.0, Shape::LogPercent, hint)
}

macro_rules! table {
    ($($name:ident = $id:literal, $module:literal, $spec:expr;)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[repr(usize)]
        enum Index { $($name,)* Count }
        $(pub const $name: usize = Index::$name as usize;)*
        pub const COUNT: usize = Index::Count as usize;
        pub static TABLE: [Param; COUNT] = [$(param($id, $module, $spec),)*];
    };
}

table! {
    SKINS_LEVEL = 100, "Skins", level("skins_level", "Skins Level");
    SKINS_PAN = 101, "Skins", pan("skins_pan", "Skins Pan", 0.0);
    SKINS_TUNE = 102, "Skins", tune("skins_tune", "Skins Tune");
    SKINS_RING = 103, "Skins", ring("skins_ring", "Skins Ring", "How long the open notes of congas, bongos and timbales last.");
    SKINS_TONE = 104, "Skins", percent("skins_tone", "Skins Tone", 0.5, "Thick old hide, dark, to thin fresh skin, bright.");

    BELLS_LEVEL = 110, "Bells", level("bells_level", "Bells Level");
    BELLS_PAN = 111, "Bells", pan("bells_pan", "Bells Pan", 0.2);
    BELLS_TUNE = 112, "Bells", tune("bells_tune", "Bells Tune");
    BELLS_RING = 113, "Bells", ring("bells_ring", "Bells Ring", "How freely cowbell, timbale shell and triangle ring: a hand on them, or none.");

    TAMBOURINE_LEVEL = 120, "Tambourine", level("tambourine_level", "Tambourine Level");
    TAMBOURINE_PAN = 121, "Tambourine", pan("tambourine_pan", "Tambourine Pan", 0.3);
    TAMBOURINE_TUNE = 122, "Tambourine", tune("tambourine_tune", "Tambourine Tune");
    TAMBOURINE_RING = 123, "Tambourine", ring("tambourine_ring", "Tambourine Ring", "How long the jingles ring.");
    TAMBOURINE_SKIN = 124, "Tambourine", percent("tambourine_skin", "Tambourine Skin", 0.0, "An open frame, or one with a skin that is struck too.");

    SHAKER_LEVEL = 130, "Shaker", level("shaker_level", "Shaker Level");
    SHAKER_PAN = 131, "Shaker", pan("shaker_pan", "Shaker Pan", -0.3);
    SHAKER_TUNE = 132, "Shaker", tune("shaker_tune", "Shaker Tune");
    SHAKER_FILL = 133, "Shaker", percent("shaker_fill", "Shaker Fill", 0.5, "A few heavy grains, or many fine ones.");

    CLAPS_LEVEL = 140, "Claps", level("claps_level", "Claps Level");
    CLAPS_PAN = 141, "Claps", pan("claps_pan", "Claps Pan", 0.0);
    CLAPS_TUNE = 142, "Claps", tune("claps_tune", "Claps Tune");
    CLAPS_PEOPLE = 143, "Claps", spec("claps_people", "Claps People", (1.0, 7.0), 5.0, Shape::Steps, "How many clap.");

    WOOD_LEVEL = 150, "Wood", level("wood_level", "Wood Level");
    WOOD_PAN = 151, "Wood", pan("wood_pan", "Wood Pan", -0.2);
    WOOD_TUNE = 152, "Wood", tune("wood_tune", "Wood Tune");

    HANDS = 160, "Playing", percent("hands", "Hands", 0.6, "How much the left hand differs from the right in quick strokes on skins: softer, elsewhere, a little late.");
    VARY = 161, "Playing", percent("vary", "Vary", 0.5, "How much two strokes differ in place, force and fingers.");
    SEED = 162, "Playing", spec("seed", "Seed", (1.0, 99.0), 1.0, Shape::Steps, "Which of all players, and which jingles and people: the same number plays the same again.");

    ROOM = 170, "Output", percent("room", "Room", 0.15, "The small room they stand in; 0 is none.");
    VOLUME = 171, "Output", spec("volume", "Volume", (SHUT, 12.0), 0.0, DB, "How loud the output is.");
}

/// Level, pan and tune of each group, in the order of the groups in [`crate::keys`].
pub const GROUP: [[usize; 3]; crate::keys::GROUPS] = [
    [SKINS_LEVEL, SKINS_PAN, SKINS_TUNE],
    [BELLS_LEVEL, BELLS_PAN, BELLS_TUNE],
    [TAMBOURINE_LEVEL, TAMBOURINE_PAN, TAMBOURINE_TUNE],
    [SHAKER_LEVEL, SHAKER_PAN, SHAKER_TUNE],
    [CLAPS_LEVEL, CLAPS_PAN, CLAPS_TUNE],
    [WOOD_LEVEL, WOOD_PAN, WOOD_TUNE],
];

/// Faders whose lowest value is silence.
pub const FADERS: [usize; 1] = [VOLUME];

pub fn defaults() -> Values {
    std::array::from_fn(|i| TABLE[i].spec.default)
}

/// Index of the parameter with this key.
pub fn index_of(key: &str) -> Option<usize> {
    TABLE.iter().position(|p| p.spec.key == key)
}

/// A level in dB as a gain; a shut fader lets nothing through.
pub fn gain(db: f32) -> f32 {
    if db <= SHUT { 0.0 } else { 10f32.powf(db / 20.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_consistent() {
        for (i, p) in TABLE.iter().enumerate() {
            let s = &p.spec;
            assert!(s.min < s.max && (s.min..=s.max).contains(&s.default), "{}", s.key);
            assert_eq!(TABLE.iter().position(|q| q.id == p.id), Some(i), "id {} is used twice", p.id);
            assert_eq!(index_of(s.key), Some(i), "key {} is used twice", s.key);
            assert!(TABLE.iter().filter(|q| q.spec.name == s.name).count() == 1, "name {} is used twice", s.name);
        }
        for [level, pan, tune] in GROUP {
            assert!(TABLE[level].spec.key.ends_with("_level") && TABLE[pan].spec.key.ends_with("_pan") && TABLE[tune].spec.key.ends_with("_tune"));
        }
    }
}
