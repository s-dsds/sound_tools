//! Every parameter of the synthesiser. A sound is nothing but these values, so whatever can be
//! heard can be automated, saved and drawn from one flat table.
//!
//! Indices are for the running program only. Saved sounds use the keys and hosts use the ids;
//! both are permanent.

use crate::matrix::{SOURCES, TARGETS};
use dsp_kit::rates::{RATE_1_16, RATE_1_4, RATE_LABELS};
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

pub const OSCS: usize = 3;
/// Most copies of an oscillator.
pub const COPIES: usize = 9;
pub const ENVS: usize = 3;
pub const LFOS: usize = 2;
pub const SLOTS: usize = 8;
/// Notes a chord adds to the key.
pub const ADDED: usize = 4;

pub const WAVES: [&str; 6] = ["Saw", "Pulse", "Triangle", "Sine", "Noise", "Cut saw"];
pub const SUB_WAVES: [&str; 3] = ["Sine", "Triangle", "Square"];
pub const SUB_OCTAVES: [&str; 3] = ["Same", "-1 oct", "-2 oct"];
pub const MODES: [&str; 3] = ["Poly", "Mono", "Legato"];
pub const FILTERS: [&str; 7] = ["Off", "Ladder 24", "Ladder 12", "Low 12", "Band 12", "High 12", "Notch"];
pub const LFO_SHAPES: [&str; 7] = ["Sine", "Triangle", "Rise", "Fall", "Square", "Steps", "Drift"];
pub const LFO_MODES: [&str; 3] = ["Note", "Free", "Song"];
pub const DRIVES: [&str; 4] = ["Off", "Hard clip", "Fold", "Tube"];
pub const PLACES: [&str; 2] = ["Each note", "Together"];
pub const QUALITIES: [&str; 2] = ["Classic", "Clean"];
pub const ENSEMBLES: [&str; 4] = ["Off", "Slow", "Fast", "Ensemble"];

const MS: Shape = Shape::Log { decimals: 0, unit: "ms" };
const FINE_MS: Shape = Shape::Log { decimals: 1, unit: "ms" };
const SEMITONES: Shape = Shape::Linear { decimals: 1, unit: "st" };
const CENTS: Shape = Shape::Linear { decimals: 1, unit: "ct" };
const HZ: Shape = Shape::Log { decimals: 2, unit: "Hz" };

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

/// Offsets within an oscillator.
pub mod osc {
    pub const WAVE: usize = 0;
    pub const LEVEL: usize = 1;
    pub const OCTAVE: usize = 2;
    pub const SEMI: usize = 3;
    pub const FINE: usize = 4;
    pub const WIDTH: usize = 5;
    pub const LEN: usize = 6;
}

macro_rules! oscillator {
    ($n:literal, $id:literal, $level:literal) => {{
        const M: &str = concat!("Osc ", $n);
        const L: f32 = $level;
        [
            param($id, M, choice(concat!("osc", $n, "_wave"), concat!("Osc ", $n, " Wave"), &WAVES, 0.0, "The waveform.")),
            param($id + 1, M, percent(concat!("osc", $n, "_level"), concat!("Osc ", $n, " Level"), L, "How loud it goes into the filter.")),
            param($id + 2, M, spec(concat!("osc", $n, "_octave"), concat!("Osc ", $n, " Octave"), (-3.0, 3.0), 0.0, Shape::Steps, "Whole octaves up or down.")),
            param($id + 3, M, spec(concat!("osc", $n, "_semi"), concat!("Osc ", $n, " Semitones"), (-12.0, 12.0), 0.0, Shape::Steps, "Semitones up or down.")),
            param($id + 4, M, spec(concat!("osc", $n, "_fine"), concat!("Osc ", $n, " Fine"), (-100.0, 100.0), 0.0, CENTS, "Cents up or down.")),
            param($id + 5, M, spec(concat!("osc", $n, "_width"), concat!("Osc ", $n, " Width"), (0.02, 0.98), 0.5, Shape::Percent, "How long the pulse is; for noise, how bright.")),
        ]
    }};
}
const OSC1: [Param; osc::LEN] = oscillator!(1, 100, 0.8);
const OSC2: [Param; osc::LEN] = oscillator!(2, 110, 0.0);
const OSC3: [Param; osc::LEN] = oscillator!(3, 120, 0.0);

const SUB: [Param; 4] = [
    param(130, "Sub", choice("sub_wave", "Sub Wave", &SUB_WAVES, 0.0, "The waveform under the oscillators.")),
    param(131, "Sub", percent("sub_level", "Sub Level", 0.0, "How loud the sub is.")),
    param(132, "Sub", choice("sub_octave", "Sub Octave", &SUB_OCTAVES, 1.0, "How far under the key it plays.")),
    param(133, "Sub", toggle("sub_direct", "Sub Direct", 0.0, "Past the filter and the distortion, so the bottom stays clean.")),
];

const CROSS: [Param; 3] = [
    param(140, "Cross", toggle("sync", "Sync", 0.0, "Oscillator 2 restarts with every cycle of oscillator 1.")),
    param(141, "Cross", percent("fm", "Bend 1 by 2", 0.0, "Oscillator 2 bends the phase of oscillator 1: bells and grit.")),
    param(142, "Cross", percent("ring", "Ring 1 x 2", 0.0, "The product of oscillators 1 and 2.")),
];

const UNISON: [Param; 5] = [
    param(150, "Unison", spec("unison", "Unison", (1.0, COPIES as f32), 1.0, Shape::Steps, "Copies of every oscillator.")),
    param(151, "Unison", spec("detune", "Detune", (0.0, 100.0), 12.0, CENTS, "How far the outermost copies are from the middle.")),
    param(152, "Unison", percent("spread", "Spread", 0.5, "How far the copies are spread over the stereo field.")),
    param(153, "Unison", percent("drift", "Drift", 0.15, "Slow wandering of the oscillators, as in old hardware.")),
    param(154, "Unison", toggle("restart", "Restart", 0.0, "Every note starts its waves at the same point, for kicks.")),
];

const PITCH: [Param; 5] = [
    param(160, "Pitch", choice("mode", "Voices", &MODES, 0.0, "Many notes, one note, or one note that slides when tied.")),
    param(161, "Pitch", spec("glide", "Glide", (0.0, 2000.0), 0.0, Shape::Linear { decimals: 0, unit: "ms" }, "Time from the last pitch to the new one.")),
    param(162, "Pitch", toggle("glide_tied", "Glide Tied", 0.0, "Glide only while another key is still down.")),
    param(163, "Pitch", spec("tune", "Tune", (-24.0, 24.0), 0.0, SEMITONES, "Moves everything.")),
    param(164, "Pitch", spec("bend", "Bend Range", (0.0, 24.0), 2.0, Shape::Steps, "Semitones of the pitch wheel.")),
];

const PATH: [Param; 7] = [
    param(170, "Pitch Path", spec("pitch_start", "Path Start", (-60.0, 60.0), 0.0, SEMITONES, "Where the pitch starts, against the key.")),
    param(171, "Pitch Path", spec("pitch_time", "Path Time", (1.0, 4000.0), 60.0, MS, "Time to the turning point.")),
    param(172, "Pitch Path", spec("pitch_turn", "Path Turn", (-60.0, 60.0), 0.0, SEMITONES, "The pitch at the turning point.")),
    param(173, "Pitch Path", spec("pitch_back", "Path Back", (1.0, 4000.0), 60.0, MS, "Time from there to the key's own pitch.")),
    param(174, "Pitch Path", percent("pitch_curve", "Path Curve", 0.4, "Straight, or fast first and slow later.")),
    param(175, "Pitch Path", spec("pitch_fall", "Path Fall", (-60.0, 60.0), 0.0, SEMITONES, "Where the pitch goes once the key is up.")),
    param(176, "Pitch Path", spec("pitch_fall_time", "Path Fall Time", (1.0, 4000.0), 200.0, MS, "Time it takes to get there.")),
];

const fn added(key: &'static str, name: &'static str) -> Spec {
    spec(key, name, (-24.0, 36.0), 0.0, Shape::Steps, "A note of your own chord in semitones from the key; 0 for none.")
}
const CHORD: [Param; 1 + ADDED] = [
    param(180, "Chord", choice("chord", "Chord", &crate::chord::NAMES, 0.0, "What one key plays.")),
    param(181, "Chord", added("chord_a", "Chord Note A")),
    param(182, "Chord", added("chord_b", "Chord Note B")),
    param(183, "Chord", added("chord_c", "Chord Note C")),
    param(184, "Chord", added("chord_d", "Chord Note D")),
];

const FILTER: [Param; 7] = [
    param(190, "Filter", choice("filter", "Filter", &FILTERS, 1.0, "Which filter.")),
    param(191, "Filter", spec("cutoff", "Cutoff", (20.0, 20_000.0), 8000.0, Shape::Log { decimals: 0, unit: "Hz" }, "Where it cuts.")),
    param(192, "Filter", percent("reso", "Resonance", 0.1, "How much it rings there; at the top the ladder sings by itself.")),
    param(193, "Filter", percent("filter_drive", "Filter Drive", 0.15, "How hard the sound is pushed into it.")),
    param(194, "Filter", spec("filter_env", "Filter Envelope", (-8.0, 8.0), 0.0, Shape::Linear { decimals: 2, unit: "oct" }, "How far envelope 2 moves the cutoff.")),
    param(195, "Filter", percent("filter_key", "Filter Key", 0.3, "How far the cutoff follows the keys.")),
    param(196, "Filter", percent("filter_vel", "Filter Velocity", 0.0, "How much darker soft notes are.")),
];

/// Offsets within an envelope.
pub mod env {
    pub const ATTACK: usize = 0;
    pub const HOLD: usize = 1;
    pub const DECAY: usize = 2;
    pub const SUSTAIN: usize = 3;
    pub const RELEASE: usize = 4;
    pub const LEN: usize = 5;
}

macro_rules! envelope {
    ($n:literal, $id:literal, $name:literal, $sustain:literal, $release:literal) => {{
        const M: &str = concat!("Envelope ", $n);
        const S: f32 = $sustain;
        const R: f32 = $release;
        [
            param($id, M, spec(concat!("env", $n, "_attack"), concat!($name, " Attack"), (0.1, 8000.0), 0.5, FINE_MS, "Time to the top.")),
            param($id + 1, M, spec(concat!("env", $n, "_hold"), concat!($name, " Hold"), (0.1, 4000.0), 0.1, FINE_MS, "Time it stays there.")),
            param($id + 2, M, spec(concat!("env", $n, "_decay"), concat!($name, " Decay"), (1.0, 16_000.0), 300.0, FINE_MS, "Time down to the sustain level.")),
            param($id + 3, M, percent(concat!("env", $n, "_sustain"), concat!($name, " Sustain"), S, "Level while the key is down.")),
            param($id + 4, M, spec(concat!("env", $n, "_release"), concat!($name, " Release"), (1.0, 16_000.0), R, FINE_MS, "Time to nothing once the key is up.")),
        ]
    }};
}
const ENV1: [Param; env::LEN] = envelope!(1, 200, "Amp", 1.0, 30.0);
const ENV2: [Param; env::LEN] = envelope!(2, 210, "Filter Env", 0.0, 200.0);
const ENV3: [Param; env::LEN] = envelope!(3, 220, "Free Env", 0.0, 200.0);

const AMP: [Param; 2] = [
    param(230, "Amp", percent("amp_vel", "Velocity", 0.5, "How much softer soft notes are.")),
    param(231, "Amp", spec("volume", "Volume", (-48.0, 24.0), 0.0, Shape::Linear { decimals: 1, unit: "dB" }, "Level of everything.")),
];

/// Offsets within an LFO.
pub mod lfo {
    pub const SHAPE: usize = 0;
    pub const HZ: usize = 1;
    pub const SYNC: usize = 2;
    pub const RATE: usize = 3;
    pub const MODE: usize = 4;
    pub const FADE: usize = 5;
    pub const LEN: usize = 6;
}

macro_rules! lfo {
    ($n:literal, $id:literal, $hz:literal, $rate:expr) => {{
        const M: &str = concat!("LFO ", $n);
        const H: f32 = $hz;
        [
            param($id, M, choice(concat!("lfo", $n, "_shape"), concat!("LFO ", $n, " Shape"), &LFO_SHAPES, 0.0, "How it moves.")),
            param($id + 1, M, spec(concat!("lfo", $n, "_hz"), concat!("LFO ", $n, " Speed"), (0.02, 40.0), H, HZ, "Speed when it does not follow the tempo.")),
            param($id + 2, M, toggle(concat!("lfo", $n, "_sync"), concat!("LFO ", $n, " Sync"), 0.0, "Follow the tempo.")),
            param($id + 3, M, choice(concat!("lfo", $n, "_rate"), concat!("LFO ", $n, " Length"), &RATE_LABELS, $rate, "Length of one turn when it does.")),
            param($id + 4, M, choice(concat!("lfo", $n, "_mode"), concat!("LFO ", $n, " Start"), &LFO_MODES, 0.0, "Starts with the note, runs freely, or stays with the song.")),
            param($id + 5, M, spec(concat!("lfo", $n, "_fade"), concat!("LFO ", $n, " Fade"), (0.0, 4000.0), 0.0, Shape::Linear { decimals: 0, unit: "ms" }, "Time it takes to come in.")),
        ]
    }};
}
const LFO1: [Param; lfo::LEN] = lfo!(1, 240, 5.5, RATE_1_16 as f32);
const LFO2: [Param; lfo::LEN] = lfo!(2, 250, 0.7, RATE_1_4 as f32);

const DRIVE: [Param; 5] = [
    param(260, "Distortion", choice("dist", "Distortion", &DRIVES, 0.0, "How the wave is bent.")),
    param(261, "Distortion", spec("dist_drive", "Distortion Drive", (0.0, 48.0), 12.0, Shape::Linear { decimals: 1, unit: "dB" }, "Gain into it.")),
    param(262, "Distortion", spec("dist_tone", "Distortion Tone", (-1.0, 1.0), 0.0, Shape::Percent, "Darker or brighter after it.")),
    param(263, "Distortion", percent("dist_mix", "Distortion Mix", 1.0, "Bent against straight.")),
    param(264, "Distortion", choice("dist_place", "Distortion Place", &PLACES, 0.0, "Each note by itself, or all together: chords then growl.")),
];

const ENSEMBLE: [Param; 4] = [
    param(270, "Ensemble", choice("ensemble", "Ensemble", &ENSEMBLES, 0.0, "The chorus that belongs to the sound.")),
    param(271, "Ensemble", percent("ensemble_depth", "Ensemble Depth", 0.5, "How far it bends the pitch.")),
    param(272, "Ensemble", spec("ensemble_speed", "Ensemble Speed", (0.25, 4.0), 1.0, Shape::LogPercent, "How fast it moves.")),
    param(273, "Ensemble", percent("ensemble_mix", "Ensemble Mix", 0.5, "Moving copies against the plain sound.")),
];

/// Offsets within a slot of the matrix.
pub mod slot {
    pub const SOURCE: usize = 0;
    pub const TARGET: usize = 1;
    pub const AMOUNT: usize = 2;
    pub const VIA: usize = 3;
    pub const LEN: usize = 4;
}

macro_rules! slot {
    ($n:literal, $id:literal) => {{
        const M: &str = "Matrix";
        [
            param($id, M, choice(concat!("mod", $n, "_source"), concat!("Mod ", $n, " Source"), &SOURCES, 0.0, "What moves.")),
            param($id + 1, M, choice(concat!("mod", $n, "_target"), concat!("Mod ", $n, " Target"), &TARGETS, 0.0, "What it moves.")),
            param($id + 2, M, spec(concat!("mod", $n, "_amount"), concat!("Mod ", $n, " Amount"), (-1.0, 1.0), 0.0, Shape::Percent, "How far.")),
            param($id + 3, M, choice(concat!("mod", $n, "_via"), concat!("Mod ", $n, " Scaled By"), &SOURCES, 0.0, "A second source that opens it, such as the wheel.")),
        ]
    }};
}
const MATRIX: [[Param; slot::LEN]; SLOTS] =
    [slot!(1, 300), slot!(2, 304), slot!(3, 308), slot!(4, 312), slot!(5, 316), slot!(6, 320), slot!(7, 324), slot!(8, 328)];

/// Came later, so they stand at the end: the others keep their places.
const FINISH: [Param; 3] = [
    param(265, "Distortion", choice("dist_quality", "Distortion Quality", &QUALITIES, 0.0, "As it always was, or clean: high notes bent hard without grit.")),
    param(197, "Filter", spec("low_cut", "Low Cut", (20.0, 1000.0), 20.0, Shape::Log { decimals: 0, unit: "Hz" }, "Takes the bottom away after the distortion; all the way down it is off.")),
    param(266, "Amp", percent("air", "Air", 0.0, "Lifts what is over 9 kHz, by up to 9 dB.")),
];

const BLOCKS: [&[Param]; 27] = [
    &OSC1, &OSC2, &OSC3, &SUB, &CROSS, &UNISON, &PITCH, &PATH, &CHORD, &FILTER, &ENV1, &ENV2, &ENV3, &AMP, &LFO1, &LFO2, &DRIVE,
    &ENSEMBLE, &MATRIX[0], &MATRIX[1], &MATRIX[2], &MATRIX[3], &MATRIX[4], &MATRIX[5], &MATRIX[6], &MATRIX[7], &FINISH,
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

/// The first parameter of oscillator `n` (from 0); add an offset from [`osc`].
pub const fn osc(n: usize) -> usize {
    n * osc::LEN
}
pub const SUB_WAVE: usize = start(3);
pub const SUB_LEVEL: usize = SUB_WAVE + 1;
pub const SUB_OCTAVE: usize = SUB_WAVE + 2;
pub const SUB_DIRECT: usize = SUB_WAVE + 3;
pub const SYNC: usize = start(4);
pub const FM: usize = SYNC + 1;
pub const RING: usize = SYNC + 2;
pub const UNISON_COUNT: usize = start(5);
pub const DETUNE: usize = UNISON_COUNT + 1;
pub const SPREAD: usize = UNISON_COUNT + 2;
pub const DRIFT: usize = UNISON_COUNT + 3;
pub const RESTART: usize = UNISON_COUNT + 4;
pub const MODE: usize = start(6);
pub const GLIDE: usize = MODE + 1;
pub const GLIDE_TIED: usize = MODE + 2;
pub const TUNE: usize = MODE + 3;
pub const BEND: usize = MODE + 4;
pub const PATH_START: usize = start(7);
pub const PATH_TIME: usize = PATH_START + 1;
pub const PATH_TURN: usize = PATH_START + 2;
pub const PATH_BACK: usize = PATH_START + 3;
pub const PATH_CURVE: usize = PATH_START + 4;
pub const PATH_FALL: usize = PATH_START + 5;
pub const PATH_FALL_TIME: usize = PATH_START + 6;
pub const CHORD_KIND: usize = start(8);
pub const CHORD_NOTES: usize = CHORD_KIND + 1;
pub const FILTER_KIND: usize = start(9);
pub const CUTOFF: usize = FILTER_KIND + 1;
pub const RESO: usize = FILTER_KIND + 2;
pub const FILTER_DRIVE: usize = FILTER_KIND + 3;
pub const FILTER_ENV: usize = FILTER_KIND + 4;
pub const FILTER_KEY: usize = FILTER_KIND + 5;
pub const FILTER_VEL: usize = FILTER_KIND + 6;
/// The first parameter of envelope `n` (from 0: amplifier, filter, free); offsets in [`env`].
pub const fn env(n: usize) -> usize {
    start(10) + n * env::LEN
}
pub const AMP_VEL: usize = start(13);
pub const VOLUME: usize = AMP_VEL + 1;
/// The first parameter of LFO `n` (from 0); offsets in [`lfo`].
pub const fn lfo(n: usize) -> usize {
    start(14) + n * lfo::LEN
}
pub const DIST: usize = start(16);
pub const DIST_DRIVE: usize = DIST + 1;
pub const DIST_TONE: usize = DIST + 2;
pub const DIST_MIX: usize = DIST + 3;
pub const DIST_PLACE: usize = DIST + 4;
pub const ENSEMBLE_KIND: usize = start(17);
pub const ENSEMBLE_DEPTH: usize = ENSEMBLE_KIND + 1;
pub const ENSEMBLE_SPEED: usize = ENSEMBLE_KIND + 2;
pub const ENSEMBLE_MIX: usize = ENSEMBLE_KIND + 3;
/// The first parameter of slot `n` (from 0) of the matrix; offsets in [`slot`].
pub const fn slot(n: usize) -> usize {
    start(18) + n * slot::LEN
}

pub const DIST_QUALITY: usize = start(26);
pub const LOW_CUT: usize = DIST_QUALITY + 1;
pub const AIR: usize = DIST_QUALITY + 2;

const fn build() -> [Param; COUNT] {
    let mut out = [OSC1[0]; COUNT];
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
            if let Shape::Choice(labels) = s.shape {
                assert_eq!(labels.len() as f32, s.max + 1.0, "{}", s.key);
            }
        }
    }

    #[test]
    fn the_named_indices_point_at_what_they_say() {
        for (index, key) in [
            (osc(2) + osc::WIDTH, "osc3_width"), (SUB_DIRECT, "sub_direct"), (RING, "ring"), (RESTART, "restart"), (BEND, "bend"),
            (PATH_FALL_TIME, "pitch_fall_time"), (CHORD_NOTES + 3, "chord_d"), (FILTER_VEL, "filter_vel"),
            (env(2) + env::RELEASE, "env3_release"), (VOLUME, "volume"), (lfo(1) + lfo::FADE, "lfo2_fade"),
            (DIST_PLACE, "dist_place"), (ENSEMBLE_MIX, "ensemble_mix"), (slot(7) + slot::VIA, "mod8_via"),
            (DIST_QUALITY, "dist_quality"), (LOW_CUT, "low_cut"), (AIR, "air"),
        ] {
            assert_eq!(TABLE[index].spec.key, key);
        }
    }
}
