//! Every parameter of the instrument. A sound is nothing but these values, so whatever can be heard
//! can be automated, saved and drawn from one flat table.
//!
//! Indices are for the running program only. Saved sounds use the keys and hosts use the ids; both
//! are permanent.

use dsp_kit::rates::{RATE_1_16, RATE_LABELS};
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

pub const STAGES: usize = 3;
/// In the order of `dsp_kit::clip::Curve::ALL`.
pub const CURVES: [&str; 4] = ["Soft", "Hard", "Tube", "Fold"];
pub const PLACES: [&str; 2] = ["Before 2", "Before 3"];
pub const TIED: [&str; 2] = ["Slide", "New kick"];

const DB: Shape = Shape::Linear { decimals: 1, unit: "dB" };
const SEMITONES: Shape = Shape::Linear { decimals: 1, unit: "st" };
const MS: Shape = Shape::Linear { decimals: 0, unit: "ms" };
const LOG_MS: Shape = Shape::Log { decimals: 0, unit: "ms" };
const FINE_MS: Shape = Shape::Log { decimals: 1, unit: "ms" };
const HZ: Shape = Shape::Log { decimals: 0, unit: "Hz" };
const Q: Shape = Shape::Log { decimals: 2, unit: "" };

const fn param(id: u32, module: &'static str, spec: Spec) -> Param {
    Param { id, spec, module }
}

const fn spec(key: &'static str, name: &'static str, (min, max): (f32, f32), default: f32, shape: Shape, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape, hint }
}

const fn choice(key: &'static str, name: &'static str, labels: &'static [&'static str], default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: (labels.len() - 1) as f32, default, shape: Shape::Choice(labels), hint }
}

const fn percent(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    spec(key, name, (0.0, 1.0), default, Shape::Percent, hint)
}

const fn toggle(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    spec(key, name, (0.0, 1.0), default, Shape::Toggle, hint)
}

const PITCH: [Param; 4] = [
    param(1, "Pitch", spec("drop1", "Drop 1", (0.0, 60.0), 36.0, SEMITONES, "How far over its note the kick begins: the fast part of the fall.")),
    param(2, "Pitch", spec("drop1_time", "Drop 1 Time", (5.0, 60.0), 22.0, FINE_MS, "How long the fast part takes.")),
    param(3, "Pitch", spec("drop2", "Drop 2", (0.0, 36.0), 14.0, SEMITONES, "The slower part of the fall, on top of the fast one.")),
    param(4, "Pitch", spec("drop2_time", "Drop 2 Time", (20.0, 200.0), 70.0, FINE_MS, "How long the slower part takes; then the note is exactly in tune.")),
];

const PUNCH: [Param; 5] = [
    param(10, "Punch", percent("punch_level", "Punch Level", 0.9, "The first hit. At nothing the tail begins at once.")),
    param(11, "Punch", spec("punch_length", "Punch Length", (20.0, 200.0), 75.0, MS, "How long before it hands over to the tail.")),
    param(12, "Punch", spec("punch_drive", "Punch Drive", (0.0, 36.0), 14.0, DB, "How hard it is driven.")),
    param(13, "Punch", spec("punch_tone", "Punch Tone", (80.0, 500.0), 190.0, HZ, "Where it has its weight.")),
    param(14, "Punch", spec("punch_tone_gain", "Punch Tone Gain", (-12.0, 12.0), 5.0, DB, "How much of that weight.")),
];

const CLICK: [Param; 3] = [
    param(20, "Click", percent("click_level", "Click Level", 0.45, "The tick at the very front.")),
    param(21, "Click", spec("click_freq", "Click Freq", (800.0, 8000.0), 2400.0, HZ, "Where it begins to fall from.")),
    param(22, "Click", spec("click_time", "Click Time", (1.0, 20.0), 4.5, FINE_MS, "How long it takes to fade.")),
];

const TAIL: [Param; 3] = [
    param(30, "Tail", spec("tail_level", "Tail Level", (0.0, 1.5), 1.0, Shape::Percent, "The driven tail, without the sub.")),
    param(31, "Tail", spec("tail_low_cut", "Tail Low Cut", (40.0, 300.0), 95.0, HZ, "Under this the bottom belongs to the clean sub.")),
    param(32, "Tail", spec("swell", "Swell", (0.0, 400.0), 0.0, MS, "Tail and sub rise from nothing: reverse bass.")),
];

/// Offsets within a stage.
pub mod stage {
    pub const ON: usize = 0;
    pub const LOW_CUT: usize = 1;
    pub const BELL_FREQ: usize = 2;
    pub const BELL_GAIN: usize = 3;
    pub const BELL_Q: usize = 4;
    pub const DRIVE: usize = 5;
    pub const CURVE: usize = 6;
    pub const HIGH_CUT: usize = 7;
    pub const LEN: usize = 8;
}

macro_rules! stage {
    ($n:literal, $id:literal, $low:literal, ($freq:literal, $gain:literal, $q:literal), $drive:literal, $curve:literal, $high:literal) => {{
        const M: &str = concat!("Stage ", $n);
        const DEFAULTS: [f32; 7] = [$low, $freq, $gain, $q, $drive, $curve, $high];
        [
            param($id, M, toggle(concat!("stage", $n, "_on"), concat!("Stage ", $n), 1.0, "Off, the tail passes by.")),
            param($id + 1, M, spec(concat!("stage", $n, "_low_cut"), concat!("Stage ", $n, " Low Cut"), (20.0, 1000.0), DEFAULTS[0], HZ, "What lies under it does not reach the drive.")),
            param($id + 2, M, spec(concat!("stage", $n, "_bell_freq"), concat!("Stage ", $n, " Bell Freq"), (60.0, 8000.0), DEFAULTS[1], HZ, "What is pushed into the drive first.")),
            param($id + 3, M, spec(concat!("stage", $n, "_bell_gain"), concat!("Stage ", $n, " Bell Gain"), (-18.0, 24.0), DEFAULTS[2], DB, "How far it is lifted.")),
            param($id + 4, M, spec(concat!("stage", $n, "_bell_q"), concat!("Stage ", $n, " Bell Width"), (0.3, 8.0), DEFAULTS[3], Q, "Low is wide, high is narrow and rings.")),
            param($id + 5, M, spec(concat!("stage", $n, "_drive"), concat!("Stage ", $n, " Drive"), (0.0, 48.0), DEFAULTS[4], DB, "Gain into the curve.")),
            param($id + 6, M, choice(concat!("stage", $n, "_curve"), concat!("Stage ", $n, " Curve"), &CURVES, DEFAULTS[5], "How the wave is bent.")),
            param($id + 7, M, spec(concat!("stage", $n, "_high_cut"), concat!("Stage ", $n, " High Cut"), (1000.0, 20_000.0), DEFAULTS[6], HZ, "Takes the top off what the drive has made.")),
        ]
    }};
}
const STAGE1: [Param; stage::LEN] = stage!(1, 40, 30.0, (220.0, 6.0, 0.9), 24.0, 1.0, 14_000.0);
const STAGE2: [Param; stage::LEN] = stage!(2, 50, 110.0, (650.0, 10.0, 0.8), 20.0, 1.0, 14_000.0);
const STAGE3: [Param; stage::LEN] = stage!(3, 60, 130.0, (2200.0, 9.0, 0.6), 14.0, 0.0, 16_000.0);

const SCREAM: [Param; 6] = [
    param(70, "Scream", spec("scream_gain", "Scream Gain", (0.0, 24.0), 8.0, DB, "A bell that moves while the tail sounds: it makes the tail speak.")),
    param(71, "Scream", spec("scream_from", "Scream From", (100.0, 8000.0), 520.0, HZ, "Where it begins.")),
    param(72, "Scream", spec("scream_to", "Scream To", (100.0, 8000.0), 900.0, HZ, "Where it ends.")),
    param(73, "Scream", spec("scream_time", "Scream Time", (20.0, 1000.0), 300.0, LOG_MS, "How long it takes to get there.")),
    param(74, "Scream", spec("scream_q", "Scream Width", (0.5, 12.0), 2.2, Q, "Low is wide, high whistles.")),
    param(75, "Scream", choice("scream_place", "Scream Place", &PLACES, 1.0, "Which stage it is pushed into.")),
];

const BEND: [Param; 3] = [
    param(80, "Bend", spec("bend", "Bend", (-24.0, 24.0), 0.0, SEMITONES, "Where the pitch of the tail goes.")),
    param(81, "Bend", spec("bend_start", "Bend Start", (0.0, 500.0), 80.0, MS, "When it starts to go there.")),
    param(82, "Bend", spec("bend_time", "Bend Time", (20.0, 1000.0), 250.0, LOG_MS, "How long it takes.")),
];

const CHOP: [Param; 2] = [
    param(85, "Chop", percent("chop_depth", "Chop Depth", 0.0, "Cuts the tail into pieces in time; the sub goes on.")),
    param(86, "Chop", choice("chop_rate", "Chop Rate", &RATE_LABELS, RATE_1_16 as f32, "Length of one piece with its gap.")),
];

const SUB: [Param; 2] = [
    param(90, "Sub", percent("sub_level", "Sub Level", 0.62, "The clean sine under the tail.")),
    param(91, "Sub", percent("sub_harmonics", "Sub Harmonics", 0.0, "Rounds it off, so that small speakers have something of it.")),
];

const OUT: [Param; 11] = [
    param(100, "Out", spec("shelf", "High Shelf", (-12.0, 12.0), 3.0, DB, "Everything over 6 kHz, before the ceiling.")),
    param(101, "Out", percent("width", "Width", 0.0, "Spreads the tail over 300 Hz; the bottom stays in the middle. Wider is a little softer.")),
    param(102, "Play", spec("glide", "Glide", (0.0, 300.0), 40.0, MS, "Time from note to note when they are tied.")),
    param(103, "Play", choice("tied", "Tied Notes", &TIED, 0.0, "What a key does while another is still down.")),
    param(104, "Play", spec("release", "Release", (1.0, 400.0), 8.0, LOG_MS, "Fade once the key is up.")),
    param(105, "Play", percent("vel_level", "Velocity to Level", 0.4, "How much softer soft hits are.")),
    param(106, "Play", percent("vel_drive", "Velocity to Drive", 0.3, "How much less soft hits are driven, in stages 1 and 2.")),
    param(107, "Out", spec("tune", "Tune", (-12.0, 12.0), 0.0, Shape::Linear { decimals: 2, unit: "st" }, "Moves everything.")),
    param(108, "Out", spec("volume", "Volume", (-48.0, 12.0), 0.0, DB, "Level of everything.")),
    param(109, "Play", toggle("one_shot", "One Shot", 0.0, "Every key is a new kick of the length set, however long it is held.")),
    param(110, "Play", spec("length", "Length", (50.0, 2000.0), 350.0, LOG_MS, "Length of a one shot.")),
];

const BLOCKS: [&[Param]; 12] =
    [&PITCH, &PUNCH, &CLICK, &TAIL, &STAGE1, &STAGE2, &STAGE3, &SCREAM, &BEND, &CHOP, &SUB, &OUT];

/// Index of the first parameter of a block.
const fn start(block: usize) -> usize {
    let (mut n, mut i) = (0, 0);
    while i < block {
        n += BLOCKS[i].len();
        i += 1;
    }
    n
}

pub const COUNT: usize = start(BLOCKS.len());

pub const DROP1: usize = 0;
pub const DROP1_TIME: usize = 1;
pub const DROP2: usize = 2;
pub const DROP2_TIME: usize = 3;
pub const PUNCH_LEVEL: usize = start(1);
pub const PUNCH_LENGTH: usize = PUNCH_LEVEL + 1;
pub const PUNCH_DRIVE: usize = PUNCH_LEVEL + 2;
pub const PUNCH_TONE: usize = PUNCH_LEVEL + 3;
pub const PUNCH_TONE_GAIN: usize = PUNCH_LEVEL + 4;
pub const CLICK_LEVEL: usize = start(2);
pub const CLICK_FREQ: usize = CLICK_LEVEL + 1;
pub const CLICK_TIME: usize = CLICK_LEVEL + 2;
pub const TAIL_LEVEL: usize = start(3);
pub const TAIL_LOW_CUT: usize = TAIL_LEVEL + 1;
pub const SWELL: usize = TAIL_LEVEL + 2;
/// The first parameter of stage `n` (from 0); add an offset from [`stage`].
pub const fn stage(n: usize) -> usize {
    start(4) + n * stage::LEN
}
pub const SCREAM_GAIN: usize = start(7);
pub const SCREAM_FROM: usize = SCREAM_GAIN + 1;
pub const SCREAM_TO: usize = SCREAM_GAIN + 2;
pub const SCREAM_TIME: usize = SCREAM_GAIN + 3;
pub const SCREAM_Q: usize = SCREAM_GAIN + 4;
pub const SCREAM_PLACE: usize = SCREAM_GAIN + 5;
pub const BEND_TO: usize = start(8);
pub const BEND_START: usize = BEND_TO + 1;
pub const BEND_TIME: usize = BEND_TO + 2;
pub const CHOP_DEPTH: usize = start(9);
pub const CHOP_RATE: usize = CHOP_DEPTH + 1;
pub const SUB_LEVEL: usize = start(10);
pub const SUB_HARMONICS: usize = SUB_LEVEL + 1;
pub const SHELF: usize = start(11);
pub const WIDTH: usize = SHELF + 1;
pub const GLIDE: usize = SHELF + 2;
pub const TIED_MODE: usize = SHELF + 3;
pub const RELEASE: usize = SHELF + 4;
pub const VEL_LEVEL: usize = SHELF + 5;
pub const VEL_DRIVE: usize = SHELF + 6;
pub const TUNE: usize = SHELF + 7;
pub const VOLUME: usize = SHELF + 8;
pub const ONE_SHOT: usize = SHELF + 9;
pub const LENGTH: usize = SHELF + 10;

const fn build() -> [Param; COUNT] {
    let mut out = [PITCH[0]; COUNT];
    let (mut n, mut b) = (0, 0);
    while b < BLOCKS.len() {
        let mut i = 0;
        while i < BLOCKS[b].len() {
            out[n] = BLOCKS[b][i];
            n += 1;
            i += 1;
        }
        b += 1;
    }
    out
}

pub static TABLE: [Param; COUNT] = build();

pub fn defaults() -> Values {
    std::array::from_fn(|i| TABLE[i].spec.default)
}

/// Index of the parameter with this key.
pub fn index_of(key: &str) -> Option<usize> {
    TABLE.iter().position(|p| p.spec.key == key)
}

/// A stepped value as an index.
pub fn index(v: &Values, i: usize) -> usize {
    v[i].max(0.0) as usize
}

pub fn on(v: &Values, i: usize) -> bool {
    v[i] >= 0.5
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
            assert_eq!(TABLE.iter().position(|q| q.spec.name == s.name), Some(i), "name {} is used twice", s.name);
            if let Shape::Choice(labels) = s.shape {
                assert_eq!(labels.len() as f32, s.max + 1.0, "{}", s.key);
            }
        }
    }

    #[test]
    fn the_named_indices_point_at_what_they_say() {
        for (index, id) in [
            (DROP2_TIME, 4), (PUNCH_TONE_GAIN, 14), (CLICK_TIME, 22), (SWELL, 32), (stage(0), 40), (stage(1) + stage::BELL_Q, 54),
            (stage(2) + stage::HIGH_CUT, 67), (SCREAM_PLACE, 75), (BEND_TIME, 82), (CHOP_RATE, 86), (SUB_HARMONICS, 91), (SHELF, 100),
            (VOLUME, 108), (LENGTH, 110),
        ] {
            assert_eq!(TABLE[index].id, id);
        }
    }
}
