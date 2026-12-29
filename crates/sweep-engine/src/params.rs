//! Every parameter of the instrument. A sound is nothing but these values, so whatever can be heard
//! can be automated, saved and drawn from one flat table.
//!
//! Indices are for the running program only. Saved sounds use the keys and hosts use the ids; both
//! are permanent.
//!
//! What moves along the way has two values: `From` where the sound is quiet, `To` where it is full.
//! A riser goes from the first to the second, a fall and a hit the other way.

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

/// In the order of [`crate::shape::Direction::ALL`].
pub const DIRECTIONS: [&str; 4] = ["Up", "Down", "Hit", "Backwards"];
pub const LENGTHS: [&str; 16] = [
    "1/4 beat", "1/2 beat", "1 beat", "2 beats", "3 beats", "4 beats", "6 beats", "8 beats", "12 beats", "16 beats", "24 beats",
    "32 beats", "48 beats", "64 beats", "96 beats", "128 beats",
];
pub const LENGTH_BEATS: [f64; 16] = [0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0];
pub const RATES: [&str; 9] = ["1/1", "1/2", "1/4", "1/4T", "1/8", "1/8T", "1/16", "1/16T", "1/32"];
pub const RATE_BEATS: [f64; 9] = [4.0, 2.0, 1.0, 2.0 / 3.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];
/// In the order of [`crate::osc::Wave::ALL`].
pub const WAVES: [&str; 3] = ["Saw", "Square", "Sine"];
pub const KEY_UPS: [&str; 2] = ["Plays on", "Stops"];

const DB: Shape = Shape::Linear { decimals: 1, unit: "dB" };
const SEMITONES: Shape = Shape::Linear { decimals: 1, unit: "st" };
const LOG_MS: Shape = Shape::Log { decimals: 0, unit: "ms" };
const SECONDS: Shape = Shape::Log { decimals: 2, unit: "s" };
const HZ: Shape = Shape::Log { decimals: 0, unit: "Hz" };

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

const LOW: (f32, f32) = (20.0, 8000.0);
const HIGH: (f32, f32) = (100.0, 20_000.0);

const TIME: [Param; 7] = [
    param(1, "Time", choice("direction", "Direction", &DIRECTIONS, 0.0, "Up to its end, down from its start, a hit that dies away in seconds, or that hit backwards.")),
    param(2, "Time", choice("length", "Length", &LENGTHS, 9.0, "Beats of the song from the note to the end. A hit goes by its tail instead. Read when a note begins.")),
    param(3, "Time", spec("curve", "Curve", (-1.0, 1.0), 0.0, Shape::Percent, "Over nothing it holds back and hurries at the end; under nothing it is quick at first.")),
    param(4, "Time", toggle("cut_at_end", "Cut at End", 1.0, "Silent exactly at the end, so that what comes then stands alone. Off, it fades as Release says.")),
    param(5, "Time", spec("release", "Release", (5.0, 4000.0), 250.0, LOG_MS, "Fade after the end if it is not cut, or after the key.")),
    param(6, "Time", choice("key_up", "Key Up", &KEY_UPS, 0.0, "What it does when its note ends before it does.")),
    param(7, "Time", toggle("land_on_beat", "Land on Beat", 1.0, "A note that begins a hair off the grid still ends on it.")),
];

const NOISE: [Param; 7] = [
    param(10, "Noise", percent("noise_level", "Noise Level", 0.8, "The noise that opens.")),
    param(11, "Noise", spec("noise_low_from", "Noise Low Cut From", LOW, 250.0, HZ, "What lies under it is cut, where the sound is quiet.")),
    param(12, "Noise", spec("noise_low_to", "Noise Low Cut To", LOW, 900.0, HZ, "What lies under it is cut, where the sound is full.")),
    param(13, "Noise", spec("noise_high_from", "Noise High Cut From", HIGH, 600.0, HZ, "What lies over it is cut, where the sound is quiet.")),
    param(14, "Noise", spec("noise_high_to", "Noise High Cut To", HIGH, 12_000.0, HZ, "What lies over it is cut, where the sound is full.")),
    param(15, "Noise", spec("noise_reso", "Noise Resonance", (0.0, 0.8), 0.2, Shape::Percent, "Lifts the edge of the high cut, so that one hears it move.")),
    param(16, "Noise", percent("noise_smooth", "Noise Smoothness", 0.5, "Takes from white noise towards pink: less hiss.")),
];

const TONE: [Param; 10] = [
    param(20, "Tone", percent("tone_level", "Tone Level", 0.0, "The tone that climbs.")),
    param(21, "Tone", choice("tone_wave", "Tone Wave", &WAVES, 0.0, "Its wave.")),
    param(22, "Tone", spec("tone_voices", "Tone Voices", (1.0, 7.0), 5.0, Shape::Steps, "How many of them.")),
    param(23, "Tone", spec("tone_detune", "Tone Detune", (0.0, 100.0), 18.0, Shape::Linear { decimals: 0, unit: "ct" }, "From the middle to the outermost.")),
    param(24, "Tone", spec("tone_rise", "Rise", (-48.0, 48.0), 24.0, SEMITONES, "How far over its key it is where the sound is full.")),
    param(25, "Tone", spec("tone_high_from", "Tone High Cut From", HIGH, 1200.0, HZ, "What lies over it is cut, where the sound is quiet.")),
    param(26, "Tone", spec("tone_high_to", "Tone High Cut To", HIGH, 9000.0, HZ, "What lies over it is cut, where the sound is full.")),
    param(27, "Tone", spec("alarm", "Alarm", (-24.0, 24.0), 0.0, SEMITONES, "A second pitch it goes to and fro with.")),
    param(28, "Tone", choice("alarm_rate", "Alarm Rate", &RATES, 4.0, "There and back in this time.")),
    param(29, "Tone", percent("alarm_glide", "Alarm Glide", 0.0, "Nothing jumps, all of it wails.")),
];

const PULSE: [Param; 3] = [
    param(30, "Pulse", percent("pulse_depth", "Pulse Depth", 0.0, "Chops the sound in time.")),
    param(31, "Pulse", choice("pulse_rate", "Pulse Rate", &RATES, 2.0, "One pulse with its gap.")),
    param(32, "Pulse", toggle("rush", "Rush", 0.0, "In the last quarter of the way the pulses become 1/4, 1/8, 1/16 and 1/32.")),
];

const IMPACT: [Param; 13] = [
    param(40, "Impact", percent("sub_level", "Sub Level", 0.0, "The sine that falls under a hit.")),
    param(41, "Impact", spec("sub_from", "Sub From", (40.0, 400.0), 110.0, HZ, "Where it begins.")),
    param(42, "Impact", spec("sub_to", "Sub To", (20.0, 120.0), 32.0, HZ, "Where it comes to rest.")),
    param(43, "Impact", spec("sub_fall", "Fall", (0.3, 3.0), 0.8, SECONDS, "How long it falls. It is gone after a little more than one and a half times that.")),
    param(44, "Impact", toggle("sub_key", "Sub on Key", 0.0, "It comes to rest on the note played, in the octave from 32 Hz up.")),
    param(45, "Impact", percent("crack_level", "Crack Level", 0.0, "The first four milliseconds.")),
    param(46, "Impact", percent("body_level", "Body Level", 0.0, "The burst of noise that gets darker as it dies.")),
    param(47, "Impact", spec("body_from", "Body Dark", (100.0, 2000.0), 250.0, HZ, "How dark the burst is at last.")),
    param(48, "Impact", spec("body_to", "Body Bright", (1000.0, 20_000.0), 12_000.0, HZ, "How bright it is at first.")),
    param(49, "Impact", spec("tail", "Tail", (0.3, 8.0), 2.5, SECONDS, "How long a hit lasts.")),
    param(50, "Impact", percent("smear", "Smear", 0.6, "Spreads the burst out in time and to the sides.")),
    param(51, "Impact", percent("ring_level", "Ring Level", 0.0, "Struck metal, tuned to the key.")),
    param(52, "Impact", spec("ring_time", "Ring Time", (0.3, 8.0), 3.0, SECONDS, "How long the metal rings.")),
];

const OUT: [Param; 10] = [
    param(60, "Out", spec("start_level", "Start Level", (-60.0, 0.0), -30.0, DB, "How loud it is where it is quiet: the start of a riser, the end of a fall.")),
    param(61, "Out", percent("width_from", "Width From", 0.3, "To the sides, where the sound is quiet.")),
    param(62, "Out", percent("width_to", "Width To", 1.0, "To the sides, where the sound is full.")),
    param(63, "Out", spec("low_cut", "Low Cut", (20.0, 1000.0), 200.0, HZ, "Noise and tone have nothing under it, nor has a hit that runs backwards. A hit is not cut.")),
    param(64, "Out", spec("mono_below", "Mono Below", (60.0, 400.0), 150.0, HZ, "Under this both sides are the same.")),
    param(65, "Out", spec("push", "Push", (0.0, 18.0), 3.0, DB, "Gain into the round ceiling.")),
    param(66, "Out", percent("vel_level", "Velocity to Level", 0.6, "How much softer soft notes are.")),
    param(67, "Out", spec("tune", "Tune", (-12.0, 12.0), 0.0, Shape::Linear { decimals: 2, unit: "st" }, "Moves the tone and the metal.")),
    param(68, "Out", spec("volume", "Volume", (-48.0, 12.0), 0.0, DB, "Level of everything.")),
    param(69, "Out", spec("seed", "Seed", (1.0, 99.0), 1.0, Shape::Steps, "Another number, another noise of the same kind.")),
];

const BLOCKS: [&[Param]; 6] = [&TIME, &NOISE, &TONE, &PULSE, &IMPACT, &OUT];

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

pub const DIRECTION: usize = 0;
pub const LENGTH: usize = 1;
pub const CURVE: usize = 2;
pub const CUT_AT_END: usize = 3;
pub const RELEASE: usize = 4;
pub const KEY_UP: usize = 5;
pub const LAND: usize = 6;
pub const NOISE_LEVEL: usize = start(1);
pub const NOISE_LOW_FROM: usize = NOISE_LEVEL + 1;
pub const NOISE_LOW_TO: usize = NOISE_LEVEL + 2;
pub const NOISE_HIGH_FROM: usize = NOISE_LEVEL + 3;
pub const NOISE_HIGH_TO: usize = NOISE_LEVEL + 4;
pub const NOISE_RESO: usize = NOISE_LEVEL + 5;
pub const NOISE_SMOOTH: usize = NOISE_LEVEL + 6;
pub const TONE_LEVEL: usize = start(2);
pub const TONE_WAVE: usize = TONE_LEVEL + 1;
pub const TONE_VOICES: usize = TONE_LEVEL + 2;
pub const TONE_DETUNE: usize = TONE_LEVEL + 3;
pub const TONE_RISE: usize = TONE_LEVEL + 4;
pub const TONE_HIGH_FROM: usize = TONE_LEVEL + 5;
pub const TONE_HIGH_TO: usize = TONE_LEVEL + 6;
pub const ALARM: usize = TONE_LEVEL + 7;
pub const ALARM_RATE: usize = TONE_LEVEL + 8;
pub const ALARM_GLIDE: usize = TONE_LEVEL + 9;
pub const PULSE_DEPTH: usize = start(3);
pub const PULSE_RATE: usize = PULSE_DEPTH + 1;
pub const RUSH: usize = PULSE_DEPTH + 2;
pub const SUB_LEVEL: usize = start(4);
pub const SUB_FROM: usize = SUB_LEVEL + 1;
pub const SUB_TO: usize = SUB_LEVEL + 2;
pub const SUB_FALL: usize = SUB_LEVEL + 3;
pub const SUB_KEY: usize = SUB_LEVEL + 4;
pub const CRACK_LEVEL: usize = SUB_LEVEL + 5;
pub const BODY_LEVEL: usize = SUB_LEVEL + 6;
pub const BODY_FROM: usize = SUB_LEVEL + 7;
pub const BODY_TO: usize = SUB_LEVEL + 8;
pub const TAIL: usize = SUB_LEVEL + 9;
pub const SMEAR: usize = SUB_LEVEL + 10;
pub const RING_LEVEL: usize = SUB_LEVEL + 11;
pub const RING_TIME: usize = SUB_LEVEL + 12;
pub const START_LEVEL: usize = start(5);
pub const WIDTH_FROM: usize = START_LEVEL + 1;
pub const WIDTH_TO: usize = START_LEVEL + 2;
pub const LOW_CUT: usize = START_LEVEL + 3;
pub const MONO_BELOW: usize = START_LEVEL + 4;
pub const PUSH: usize = START_LEVEL + 5;
pub const VEL_LEVEL: usize = START_LEVEL + 6;
pub const TUNE: usize = START_LEVEL + 7;
pub const VOLUME: usize = START_LEVEL + 8;
pub const SEED: usize = START_LEVEL + 9;

const fn build() -> [Param; COUNT] {
    let mut out = [TIME[0]; COUNT];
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

/// Reads a typed value of parameter `i`. As the table says, but for a length: a number there is beats
/// ("16", "4 bars", "1/2"), never a place in the list, and must be one of the list.
pub fn parse(i: usize, text: &str) -> Option<f32> {
    if i != LENGTH {
        return TABLE[i].spec.parse(text);
    }
    let text = text.trim().to_ascii_lowercase();
    let end = text.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '/')).unwrap_or(text.len());
    let (number, unit) = text.split_at(end);
    let number = match number.split_once('/') {
        Some((a, b)) => a.parse::<f64>().ok()? / b.parse::<f64>().ok()?,
        None => number.parse().ok()?,
    };
    let beats = match unit.trim() {
        "" | "beat" | "beats" => number,
        "bar" | "bars" => 4.0 * number,
        _ => return None,
    };
    LENGTH_BEATS.iter().position(|b| (b - beats).abs() < 1e-6).map(|i| i as f32)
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
            (LAND, 7), (NOISE_LEVEL, 10), (NOISE_SMOOTH, 16), (TONE_LEVEL, 20), (ALARM_GLIDE, 29), (RUSH, 32), (SUB_LEVEL, 40),
            (CRACK_LEVEL, 45), (TAIL, 49), (RING_TIME, 52), (START_LEVEL, 60), (PUSH, 65), (VOLUME, 68), (SEED, 69),
        ] {
            assert_eq!(TABLE[index].id, id);
        }
    }

    #[test]
    fn a_length_is_typed_in_beats_or_bars() {
        for (i, (label, beats)) in LENGTHS.iter().zip(LENGTH_BEATS).enumerate() {
            assert_eq!(parse(LENGTH, label), Some(i as f32), "{label}");
            assert_eq!(parse(LENGTH, &beats.to_string()), Some(i as f32), "{beats}");
        }
        assert_eq!(parse(LENGTH, "4 Bars"), parse(LENGTH, "16"));
        assert_eq!(parse(LENGTH, "1 bar"), parse(LENGTH, "4 beats"));
        for wrong in ["", "5 beats", "long", "3 miles", "1/0", "-4"] {
            assert_eq!(parse(LENGTH, wrong), None, "{wrong}");
        }
        assert_eq!(parse(VOLUME, "-6 dB"), Some(-6.0));
    }
}
