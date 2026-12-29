//! The parameters: what they are called, their ranges, and their values together.

use crate::moves::ROTOR_HZ;
use dsp_kit::spec::{Shape, Spec};

pub const KIND: usize = 0;
pub const RATE: usize = 1;
pub const SYNC: usize = 2;
pub const DEPTH: usize = 3;
pub const FEEDBACK: usize = 4;
pub const MIDDLE: usize = 5;
pub const STAGES: usize = 6;
pub const THROUGH_ZERO: usize = 7;
pub const ROTOR_SPEED: usize = 8;
pub const WIDTH: usize = 9;
pub const TONE: usize = 10;
pub const LOW_KEEP: usize = 11;
pub const MIX: usize = 12;
pub const OUTPUT: usize = 13;

/// How many there are.
pub const COUNT: usize = 14;

pub const CHORUS: usize = 0;
pub const ENSEMBLE: usize = 1;
pub const PHASER: usize = 2;
pub const FLANGER: usize = 3;
pub const ROTOR: usize = 4;
pub static KINDS: [&str; 5] = ["Chorus", "Ensemble", "Phaser", "Flanger", "Rotor"];
pub static SYNCS: [&str; 9] = ["Free", "8 Bars", "4 Bars", "2 Bars", "1 Bar", "1/2", "1/4", "1/8", "1/16"];
/// The same in beats, a bar being four; what is free has none.
pub const SYNC_BEATS: [f64; 9] = [0.0, 32.0, 16.0, 8.0, 4.0, 2.0, 1.0, 0.5, 0.25];
pub static STAGE_NAMES: [&str; 4] = ["4", "6", "8", "12"];
pub const STAGE_COUNTS: [usize; 4] = [4, 6, 8, 12];
pub static SPEEDS: [&str; 2] = ["Slow", "Fast"];
/// No movement in notes turns faster than this, Hz.
const QUICKEST: f64 = 20.0;

/// One parameter: `id` is what a host knows it by, `spec.key` what saved states do. Neither ever changes.
#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub id: u32,
    /// The section it belongs to.
    pub section: &'static str,
    pub spec: Spec,
}

const HZ: Shape = Shape::Log { decimals: 0, unit: "Hz" };
const DB: Shape = Shape::Linear { decimals: 1, unit: "dB" };

const fn param(
    id: u32, section: &'static str, key: &'static str, name: &'static str, range: (f32, f32, f32), shape: Shape, hint: &'static str,
) -> Param {
    Param { id, section, spec: Spec { key, name, min: range.0, max: range.1, default: range.2, shape, hint } }
}

const fn choice(
    id: u32, section: &'static str, key: &'static str, name: &'static str, labels: &'static [&'static str], hint: &'static str,
) -> Param {
    param(id, section, key, name, (0.0, (labels.len() - 1) as f32, 0.0), Shape::Choice(labels), hint)
}

const MOVE: &str = "Movement";
const KINDLY: &str = "Kind";
const PLACE: &str = "Place";
const OUT: &str = "Output";

/// In the order of the constants above.
pub static PARAMS: [Param; COUNT] = [
    choice(
        1, MOVE, "kind", "Kind", &KINDS,
        "Voices that wander beside the sound, notches that sweep through it, or a horn and a drum that turn.",
    ),
    param(
        2, MOVE, "rate", "Rate", (0.02, 10.0, 0.6), Shape::Log { decimals: 2, unit: "Hz" },
        "Turns in a second. The rotor has Rotor Speed instead.",
    ),
    choice(3, MOVE, "sync", "Rate Sync", &SYNCS, "One turn in so many bars or notes of the song; then Rate does nothing."),
    param(4, MOVE, "depth", "Depth", (0.0, 1.0, 0.4), Shape::Percent, "How far it swings."),
    param(
        5, KINDLY, "feedback", "Feedback", (-0.9, 0.9, 0.0), Shape::Percent,
        "Phaser and flanger: sharpens the peaks between the notches. Below zero they lie where the notches of the other side are.",
    ),
    param(
        6, KINDLY, "middle", "Middle", (100.0, 5000.0, 700.0), HZ,
        "Phaser and flanger: the middle of the sweep. The flanger's first notch is there; through zero it has none.",
    ),
    choice(7, KINDLY, "stages", "Stages", &STAGE_NAMES, "Phaser: two stages make a notch."),
    param(
        8, KINDLY, "through_zero", "Through Zero", (0.0, 1.0, 0.0), Shape::Toggle,
        "Flanger: the moving sound overtakes the dry one, which waits 1.5 ms for it.",
    ),
    choice(9, KINDLY, "rotor_speed", "Rotor Speed", &SPEEDS, "Rotor: the horn takes a second to change its speed, the drum four."),
    param(
        10, PLACE, "width", "Width", (0.0, 1.0, 0.8), Shape::Percent,
        "How different the two sides move. At 0 % they are the same.",
    ),
    param(
        11, PLACE, "tone", "Tone", (1000.0, 20_000.0, 20_000.0), HZ,
        "Takes the top off what moves, never off the dry sound. All the way up it is not there.",
    ),
    param(12, PLACE, "low_keep", "Low Keep", (20.0, 500.0, 120.0), HZ, "What is below stays dry and in the middle."),
    param(
        20, OUT, "mix", "Mix", (0.0, 1.0, 0.5), Shape::Percent,
        "At 0 % the effect is not there, at 100 % only what moves is heard. The rotor wants 100 %.",
    ),
    param(21, OUT, "output", "Output", (-24.0, 12.0, 0.0), DB, "The level of everything."),
];

/// The place of the parameter with this key.
pub fn index_of(key: &str) -> Option<usize> {
    PARAMS.iter().position(|p| p.spec.key == key)
}

/// A value for every parameter, always within its range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings([f32; COUNT]);

impl Default for Settings {
    fn default() -> Self {
        Self(std::array::from_fn(|i| PARAMS[i].spec.default))
    }
}

impl Settings {
    pub fn from_fn(value: impl Fn(usize) -> f32) -> Self {
        Self(std::array::from_fn(|i| PARAMS[i].spec.sanitize(value(i))))
    }

    pub fn set(&mut self, index: usize, value: f32) {
        self.0[index] = PARAMS[index].spec.sanitize(value);
    }

    #[must_use]
    pub fn with(mut self, index: usize, value: f32) -> Self {
        self.set(index, value);
        self
    }

    #[inline]
    pub fn get(&self, index: usize) -> f64 {
        f64::from(self.0[index])
    }

    #[inline]
    pub fn on(&self, index: usize) -> bool {
        self.0[index] >= 0.5
    }

    #[inline]
    pub fn choice(&self, index: usize) -> usize {
        self.0[index] as usize
    }

    pub fn values(&self) -> &[f32; COUNT] {
        &self.0
    }

    /// Turns in a second at this tempo.
    pub fn hz(&self, bpm: f64) -> f64 {
        match SYNC_BEATS[self.choice(SYNC)] {
            0.0 => self.get(RATE),
            beats => (bpm / 60.0 / beats).min(QUICKEST),
        }
    }

    /// Hz of the rotor's horn and drum.
    pub fn rotor(&self) -> [f64; 2] {
        ROTOR_HZ[self.choice(ROTOR_SPEED)]
    }

    pub fn stages(&self) -> usize {
        STAGE_COUNTS[self.choice(STAGES)]
    }

    /// What really goes back to the start of the phaser or the flanger.
    pub fn back(&self) -> f64 {
        match self.choice(KIND) {
            PHASER => self.get(FEEDBACK) * 0.8 / 0.9,
            FLANGER => self.get(FEEDBACK),
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_matches_its_constants_and_nothing_is_there_twice() {
        for (index, key) in [
            (KIND, "kind"), (RATE, "rate"), (SYNC, "sync"), (DEPTH, "depth"), (FEEDBACK, "feedback"), (MIDDLE, "middle"),
            (STAGES, "stages"), (THROUGH_ZERO, "through_zero"), (ROTOR_SPEED, "rotor_speed"), (WIDTH, "width"), (TONE, "tone"),
            (LOW_KEEP, "low_keep"), (MIX, "mix"), (OUTPUT, "output"),
        ] {
            assert_eq!(index_of(key), Some(index), "{key}");
        }
        for (i, p) in PARAMS.iter().enumerate() {
            let s = &p.spec;
            assert!(s.min < s.max && (s.min..=s.max).contains(&s.default), "{}", s.name);
            assert_eq!(index_of(s.key), Some(i), "{} twice", s.key);
            assert!(PARAMS[..i].iter().all(|q| q.id < p.id && q.spec.name != s.name), "{}", s.name);
        }
        for (name, count) in STAGE_NAMES.iter().zip(STAGE_COUNTS) {
            assert_eq!(*name, count.to_string());
        }
    }

    #[test]
    fn a_rate_in_notes_follows_the_tempo() {
        let s = Settings::default().with(RATE, 2.0);
        assert_eq!(s.hz(90.0), 2.0);
        assert_eq!(s.with(SYNC, 4.0).hz(120.0), 0.5, "a bar at 120");
        assert_eq!(s.with(SYNC, 1.0).hz(104.0), 104.0 / 60.0 / 32.0);
        assert_eq!(s.with(SYNC, 8.0).hz(150.0), 10.0, "a sixteenth");
        assert_eq!(Settings::default().with(DEPTH, f32::NAN), Settings::default());
    }
}
