//! Every parameter of the synthesiser. A sound is nothing but these values, so whatever can be
//! heard can be automated, saved and drawn from one flat table.
//!
//! Indices are for the running program only. Saved sounds use the keys and hosts use the ids;
//! both are permanent.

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

/// Operators.
pub const OPS: usize = 6;
/// The key from which key scaling counts: the C under middle C.
pub const MIDDLE: f32 = 48.0;
/// Radians by which an operator at 0 dB bends another.
pub const RADIANS: f32 = 4.0;

const MS: Shape = Shape::Log { decimals: 0, unit: "ms" };
const FINE_MS: Shape = Shape::Log { decimals: 1, unit: "ms" };
const PLAIN_MS: Shape = Shape::Linear { decimals: 0, unit: "ms" };
const CENTS: Shape = Shape::Linear { decimals: 1, unit: "ct" };
const DB: Shape = Shape::Linear { decimals: 1, unit: "dB" };
const HZ: Shape = Shape::Log { decimals: 2, unit: "Hz" };

const fn param(id: u32, module: &'static str, spec: Spec) -> Param {
    Param { id, spec, module }
}

const fn spec(key: &'static str, name: &'static str, (min, max): (f32, f32), default: f32, shape: Shape, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape, hint }
}

const fn percent(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    spec(key, name, (0.0, 1.0), default, Shape::Percent, hint)
}

const SOUND: [Param; 10] = [
    param(10, "Sound", spec("glass", "Glass", (-12.0, 12.0), 0.0, DB, "How far all operators bend each other: round or bright.")),
    param(11, "Sound", spec("bell", "Bell", (-12.0, 12.0), 0.0, DB, "The same for operators over six times the key alone: the ping at the start.")),
    param(12, "Sound", spec("body", "Body", (-12.0, 12.0), 0.0, DB, "The same for operators up to six times the key: warmth, then growl.")),
    param(13, "Sound", spec("attack", "Attack", (0.1, 10.0), 1.0, Shape::LogPercent, "Makes every rise shorter or longer.")),
    param(14, "Sound", spec("release", "Release", (0.1, 10.0), 1.0, Shape::LogPercent, "Makes every release shorter or longer.")),
    param(15, "Sound", spec("detune", "Detune", (0.0, 2.0), 1.0, Shape::Percent, "How much of its detuning the sound uses; 0 stands still.")),
    param(16, "Sound", spec("velocity", "Velocity", (0.0, 2.0), 1.0, Shape::Percent, "How much soft and hard notes differ, in tone and level.")),
    param(17, "Sound", percent("width", "Width", 1.0, "Everything that differs between left and right; 0 is mono.")),
    param(18, "Sound", spec("volume", "Volume", (-48.0, 24.0), 0.0, DB, "Level of everything.")),
    param(19, "Sound", spec("bend", "Bend Range", (0.0, 24.0), 2.0, Shape::Steps, "Semitones of the pitch wheel.")),
];

const VOICE: [Param; 6] = [
    param(30, "Voice", Spec {
        key: "algorithm",
        name: "Algorithm",
        min: 0.0,
        max: (crate::algorithm::COUNT - 1) as f32,
        default: 0.0,
        shape: Shape::Choice(&crate::algorithm::NAMES),
        hint: "Which operators are heard and which ones bend them.",
    }),
    param(31, "Voice", percent("feedback", "Feedback", 0.0, "Operator 6 bends itself: from a sine toward a saw.")),
    param(32, "Voice", spec("unison", "Unison", (1.0, 2.0), 1.0, Shape::Steps, "Two of everything, one on each side.")),
    param(33, "Voice", spec("unison_detune", "Unison Detune", (0.0, 50.0), 8.0, CENTS, "How far the two are apart.")),
    param(34, "Voice", percent("key_pan", "Key Pan", 0.0, "Low keys to the left, high ones to the right.")),
    param(35, "Voice", spec("tune", "Tune", (-24.0, 24.0), 0.0, Shape::Linear { decimals: 2, unit: "st" }, "Moves everything.")),
];

const FILTER: [Param; 8] = [
    param(40, "Filter", spec("cutoff", "Cutoff", (120.0, 20_000.0), 20_000.0, Shape::Log { decimals: 0, unit: "Hz" }, "A soft low-pass; at the top it is out of the way.")),
    param(41, "Filter", spec("filter_env", "Filter Envelope", (-6.0, 6.0), 0.0, Shape::Linear { decimals: 2, unit: "oct" }, "How far its envelope moves the cutoff.")),
    param(42, "Filter", spec("filter_attack", "Filter Attack", (1.0, 10_000.0), 10.0, FINE_MS, "Time to the top.")),
    param(43, "Filter", spec("filter_decay", "Filter Decay", (5.0, 60_000.0), 1000.0, MS, "Time to fall by 60 dB.")),
    param(44, "Filter", percent("filter_sustain", "Filter Sustain", 0.5, "Where the fall ends while the key is down.")),
    param(45, "Filter", spec("filter_release", "Filter Release", (5.0, 60_000.0), 500.0, MS, "Time to fall by 60 dB once the key is up.")),
    param(46, "Filter", percent("filter_key", "Filter Key", 0.0, "How far the cutoff follows the keys.")),
    param(47, "Filter", percent("filter_vel", "Filter Velocity", 0.0, "How much darker soft notes are.")),
];

const MOVES: [Param; 6] = [
    param(50, "Vibrato", spec("vibrato_speed", "Vibrato Speed", (0.1, 9.0), 5.2, HZ, "Turns a second.")),
    param(51, "Vibrato", spec("vibrato", "Vibrato", (0.0, 100.0), 0.0, CENTS, "How far the pitch goes up and down. The wheel adds up to 50 cents.")),
    param(52, "Vibrato", spec("vibrato_delay", "Vibrato Delay", (0.0, 3000.0), 300.0, PLAIN_MS, "Time a note stands still before it comes in.")),
    param(53, "Tremolo", spec("tremolo_speed", "Tremolo Speed", (0.1, 9.0), 4.0, HZ, "Turns a second.")),
    param(54, "Tremolo", percent("tremolo", "Tremolo", 0.0, "How far the level goes down.")),
    param(55, "Tremolo", spec("tremolo_angle", "Tremolo Angle", (0.0, 180.0), 0.0, Shape::Linear { decimals: 0, unit: "deg" }, "How far the right side is behind the left: at 180 the sound goes from side to side.")),
];

/// Offsets within an operator.
pub mod op {
    pub const LEVEL: usize = 0;
    pub const RATIO: usize = 1;
    pub const FINE: usize = 2;
    pub const FIXED: usize = 3;
    pub const HZ: usize = 4;
    pub const VEL: usize = 5;
    pub const LOW: usize = 6;
    pub const HIGH: usize = 7;
    pub const RATE: usize = 8;
    pub const DELAY: usize = 9;
    pub const ATTACK: usize = 10;
    pub const DECAY1: usize = 11;
    pub const BREAK: usize = 12;
    pub const DECAY2: usize = 13;
    pub const SUSTAIN: usize = 14;
    pub const RELEASE: usize = 15;
    pub const PAN: usize = 16;
    pub const LEN: usize = 17;
}

/// The least level: silence.
pub const SILENT: f32 = -60.0;

macro_rules! operator {
    ($n:literal, $id:literal, $level:expr) => {{
        const M: &str = concat!("Operator ", $n);
        const L: f32 = $level;
        [
            param($id, M, spec(concat!("op", $n, "_level"), concat!("Op ", $n, " Level"), (SILENT, 0.0), L, DB, "How loud it is, or how far it bends: 4 radians at 0 dB.")),
            param($id + 1, M, spec(concat!("op", $n, "_ratio"), concat!("Op ", $n, " Ratio"), (0.25, 16.0), 1.0, Shape::Linear { decimals: 3, unit: "x" }, "Its frequency against the key's. Whole numbers are harmonic, others ring like metal.")),
            param($id + 2, M, spec(concat!("op", $n, "_fine"), concat!("Op ", $n, " Fine"), (-20.0, 20.0), 0.0, CENTS, "Cents up or down.")),
            param($id + 3, M, spec(concat!("op", $n, "_fixed"), concat!("Op ", $n, " Fixed"), (0.0, 1.0), 0.0, Shape::Toggle, "The same frequency for every key.")),
            param($id + 4, M, spec(concat!("op", $n, "_hz"), concat!("Op ", $n, " Frequency"), (0.1, 10_000.0), 440.0, HZ, "That frequency.")),
            param($id + 5, M, percent(concat!("op", $n, "_vel"), concat!("Op ", $n, " Velocity"), 0.3, "How much less soft notes have of it.")),
            param($id + 6, M, spec(concat!("op", $n, "_low"), concat!("Op ", $n, " Low Keys"), (-24.0, 24.0), 0.0, DB, "Level for each octave under the C below middle C.")),
            param($id + 7, M, spec(concat!("op", $n, "_high"), concat!("Op ", $n, " High Keys"), (-24.0, 24.0), 0.0, DB, "Level for each octave over the C below middle C.")),
            param($id + 8, M, percent(concat!("op", $n, "_rate"), concat!("Op ", $n, " Key Rate"), 0.0, "How much faster high keys fall and low ones slower. At 60 % the times halve in 1.4 octaves.")),
            param($id + 9, M, spec(concat!("op", $n, "_delay"), concat!("Op ", $n, " Delay"), (0.0, 2000.0), 0.0, PLAIN_MS, "Time before it begins.")),
            param($id + 10, M, spec(concat!("op", $n, "_attack"), concat!("Op ", $n, " Attack"), (1.0, 10_000.0), 2.0, FINE_MS, "Time to the top.")),
            param($id + 11, M, spec(concat!("op", $n, "_decay1"), concat!("Op ", $n, " Decay 1"), (5.0, 60_000.0), 2000.0, MS, "How fast it falls first: the time for 60 dB.")),
            param($id + 12, M, percent(concat!("op", $n, "_break"), concat!("Op ", $n, " Break"), 1.0, "The level where the second fall takes over.")),
            param($id + 13, M, spec(concat!("op", $n, "_decay2"), concat!("Op ", $n, " Decay 2"), (5.0, 60_000.0), 4000.0, MS, "How fast it falls then: the time for 60 dB.")),
            param($id + 14, M, percent(concat!("op", $n, "_sustain"), concat!("Op ", $n, " Sustain"), 1.0, "Level it stays at while the key is down.")),
            param($id + 15, M, spec(concat!("op", $n, "_release"), concat!("Op ", $n, " Release"), (5.0, 60_000.0), 150.0, MS, "How fast it goes once the key is up: the time for 60 dB.")),
            param($id + 16, M, spec(concat!("op", $n, "_pan"), concat!("Op ", $n, " Pan"), (-1.0, 1.0), 0.0, Shape::Percent, "Where it is heard, from left to right; one that bends has no place.")),
        ]
    }};
}
const OPERATORS: [[Param; op::LEN]; OPS] = [
    operator!(1, 100, 0.0), operator!(2, 120, SILENT), operator!(3, 140, SILENT), operator!(4, 160, SILENT), operator!(5, 180, SILENT),
    operator!(6, 200, SILENT),
];

const BLOCKS: [&[Param]; 10] = [
    &SOUND, &VOICE, &FILTER, &MOVES, &OPERATORS[0], &OPERATORS[1], &OPERATORS[2], &OPERATORS[3], &OPERATORS[4], &OPERATORS[5],
];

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

pub const GLASS: usize = 0;
pub const BELL: usize = 1;
pub const BODY: usize = 2;
pub const ATTACK: usize = 3;
pub const RELEASE: usize = 4;
pub const DETUNE: usize = 5;
pub const VELOCITY: usize = 6;
pub const WIDTH: usize = 7;
pub const VOLUME: usize = 8;
pub const BEND: usize = 9;
pub const ALGORITHM: usize = start(1);
pub const FEEDBACK: usize = ALGORITHM + 1;
pub const UNISON: usize = ALGORITHM + 2;
pub const UNISON_DETUNE: usize = ALGORITHM + 3;
pub const KEY_PAN: usize = ALGORITHM + 4;
pub const TUNE: usize = ALGORITHM + 5;
pub const CUTOFF: usize = start(2);
pub const FILTER_ENV: usize = CUTOFF + 1;
pub const FILTER_ATTACK: usize = CUTOFF + 2;
pub const FILTER_DECAY: usize = CUTOFF + 3;
pub const FILTER_SUSTAIN: usize = CUTOFF + 4;
pub const FILTER_RELEASE: usize = CUTOFF + 5;
pub const FILTER_KEY: usize = CUTOFF + 6;
pub const FILTER_VEL: usize = CUTOFF + 7;
pub const VIBRATO_SPEED: usize = start(3);
pub const VIBRATO: usize = VIBRATO_SPEED + 1;
pub const VIBRATO_DELAY: usize = VIBRATO_SPEED + 2;
pub const TREMOLO_SPEED: usize = VIBRATO_SPEED + 3;
pub const TREMOLO: usize = VIBRATO_SPEED + 4;
pub const TREMOLO_ANGLE: usize = VIBRATO_SPEED + 5;
/// The first parameter of operator `n` (from 0); add an offset from [`op`].
pub const fn operator(n: usize) -> usize {
    start(4) + n * op::LEN
}

const fn build() -> [Param; COUNT] {
    let mut out = [SOUND[0]; COUNT];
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
            assert_eq!(TABLE.iter().position(|q| q.spec.name == s.name), Some(i), "{} is there twice", s.name);
        }
    }

    #[test]
    fn the_named_indices_point_at_what_they_say() {
        for (index, key) in [
            (BODY, "body"), (BEND, "bend"), (TUNE, "tune"), (FILTER_VEL, "filter_vel"), (TREMOLO_ANGLE, "tremolo_angle"),
            (operator(0) + op::LEVEL, "op1_level"), (operator(3) + op::RATE, "op4_rate"), (operator(5) + op::RELEASE, "op6_release"),
        ] {
            assert_eq!(TABLE[index].spec.key, key);
        }
        assert_eq!(COUNT, operator(OPS - 1) + op::LEN);
    }
}
