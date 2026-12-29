//! The parameters: what they are called, their ranges, and their values together.

use crate::loss::Decay;
use dsp_kit::spec::{Shape, Spec};

pub const TYPE: usize = 0;
pub const DECAY: usize = 1;
pub const SIZE: usize = 2;
pub const PRE: usize = 3;
pub const PRE_SYNC: usize = 4;
pub const LOW_DECAY: usize = 5;
pub const HIGH_DECAY: usize = 6;
pub const LOW_AT: usize = 7;
pub const HIGH_AT: usize = 8;
pub const LOW_CUT: usize = 9;
pub const HIGH_CUT: usize = 10;
pub const EARLY: usize = 11;
pub const LATE: usize = 12;
pub const MOVEMENT: usize = 13;
pub const WIDTH: usize = 14;
pub const GATE_ON: usize = 15;
pub const GATE_TIME: usize = 16;
pub const GATE_FALL: usize = 17;
pub const DUCK: usize = 18;
pub const MIX: usize = 19;

/// How many there are.
pub const COUNT: usize = 20;

pub static KINDS: [&str; 4] = ["Room", "Chamber", "Plate", "Hall"];
pub static SYNCS: [&str; 9] = ["Free", "1/64", "1/32T", "1/32", "1/16T", "1/16", "1/8T", "1/16.", "1/8"];
/// The same in beats; what is free has none.
pub const SYNC_BEATS: [f64; 9] = [0.0, 0.0625, 1.0 / 12.0, 0.125, 1.0 / 6.0, 0.25, 1.0 / 3.0, 0.375, 0.5];
/// The longest pre-delay, seconds: a slow song's eighth.
pub const LONGEST_PRE: f64 = 1.0;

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
const MS: Shape = Shape::Log { decimals: 0, unit: "ms" };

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

const SPACE: &str = "Space";
const TONE: &str = "Tone";
const BALANCE: &str = "Balance";
const GATE: &str = "Gate";
const OUT: &str = "Output";

/// In the order of the constants above.
pub static PARAMS: [Param; COUNT] = [
    choice(1, SPACE, "type", "Type", &KINDS, "What the sound is in: it sets the first reflections and how they thicken."),
    param(
        2, SPACE, "decay", "Decay", (0.15, 12.0, 0.6), Shape::Log { decimals: 2, unit: "s" },
        "Seconds for the middle notes to fall by 60 dB.",
    ),
    param(3, SPACE, "size", "Size", (0.0, 1.0, 0.5), Shape::Percent, "How far the walls are apart; Decay stays as it is."),
    param(
        4, SPACE, "pre", "Pre-delay", (0.0, 250.0, 0.0), Shape::Linear { decimals: 0, unit: "ms" },
        "Silence before the space answers: keeps a lead in front of it.",
    ),
    choice(5, SPACE, "pre_sync", "Pre Sync", &SYNCS, "The pre-delay as a note length; then Pre-delay does nothing."),
    param(10, TONE, "low_decay", "Low Decay", (0.2, 2.0, 0.9), Shape::LogPercent, "How long the lows ring, against Decay."),
    param(11, TONE, "high_decay", "High Decay", (0.1, 1.0, 0.55), Shape::LogPercent, "How long the highs ring, against Decay."),
    param(12, TONE, "low_at", "Low At", (60.0, 800.0, 250.0), HZ, "Below this the lows ring as Low Decay says."),
    param(13, TONE, "high_at", "High At", (1500.0, 12_000.0, 5000.0), HZ, "Above this the highs ring as High Decay says."),
    param(14, TONE, "low_cut", "Low Cut", (20.0, 1000.0, 150.0), HZ, "The space does not hear what is below."),
    param(15, TONE, "high_cut", "High Cut", (1000.0, 20_000.0, 14_000.0), HZ, "The space does not hear what is above."),
    param(20, BALANCE, "early", "Early", (-60.0, 6.0, 0.0), DB, "The first reflections: near and clear. All the way down is none."),
    param(21, BALANCE, "late", "Late", (-60.0, 6.0, 0.0), DB, "The tail. All the way down is none."),
    param(
        22, BALANCE, "movement", "Movement", (0.0, 1.0, 0.3), Shape::Percent,
        "The walls drift a little, so that held notes stay alive.",
    ),
    param(23, BALANCE, "width", "Width", (0.0, 1.5, 1.0), Shape::Percent, "0 % is mono, 100 % a full room."),
    param(
        30, GATE, "gate_on", "Gate On", (0.0, 1.0, 0.0), Shape::Toggle,
        "Each blow opens the space for a moment, then it is cut off; Decay waits.",
    ),
    param(31, GATE, "gate_time", "Gate Time", (40.0, 800.0, 220.0), MS, "How long the space stays open after a blow."),
    param(32, GATE, "gate_fall", "Gate Fall", (5.0, 200.0, 40.0), MS, "How quickly it closes."),
    param(40, OUT, "duck", "Duck", (0.0, 18.0, 0.0), DB, "How far the space steps back while the input plays."),
    param(41, OUT, "mix", "Mix", (0.0, 1.0, 0.25), Shape::Percent, "The space against the dry sound. On a send: 100 %."),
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

    /// An amplitude; the bottom of the range is silence.
    pub(crate) fn level(&self, index: usize) -> f64 {
        if self.0[index] <= PARAMS[index].spec.min {
            0.0
        } else {
            crate::gain(self.get(index))
        }
    }

    /// Seconds of silence before the space, at this tempo.
    pub fn pre_delay(&self, bpm: f64) -> f64 {
        match SYNC_BEATS[self.choice(PRE_SYNC)] {
            0.0 => self.get(PRE) * 1e-3,
            beats => (beats * 60.0 / bpm).min(LONGEST_PRE),
        }
    }

    /// How everything dies away.
    pub fn decay(&self) -> Decay {
        let mid = self.get(DECAY);
        Decay {
            mid,
            low: mid * self.get(LOW_DECAY),
            high: mid * self.get(HIGH_DECAY),
            low_at: self.get(LOW_AT),
            high_at: self.get(HIGH_AT),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_matches_its_constants_and_nothing_is_there_twice() {
        for (index, key) in [
            (TYPE, "type"), (DECAY, "decay"), (SIZE, "size"), (PRE, "pre"), (PRE_SYNC, "pre_sync"), (LOW_DECAY, "low_decay"),
            (HIGH_DECAY, "high_decay"), (LOW_AT, "low_at"), (HIGH_AT, "high_at"), (LOW_CUT, "low_cut"), (HIGH_CUT, "high_cut"),
            (EARLY, "early"), (LATE, "late"), (MOVEMENT, "movement"), (WIDTH, "width"), (GATE_ON, "gate_on"), (GATE_TIME, "gate_time"),
            (GATE_FALL, "gate_fall"), (DUCK, "duck"), (MIX, "mix"),
        ] {
            assert_eq!(index_of(key), Some(index), "{key}");
        }
        for (i, p) in PARAMS.iter().enumerate() {
            let s = &p.spec;
            assert!(s.min < s.max && (s.min..=s.max).contains(&s.default), "{}", s.name);
            assert_eq!(index_of(s.key), Some(i), "{} twice", s.key);
            assert!(PARAMS[..i].iter().all(|q| q.id < p.id && q.spec.name != s.name), "{}", s.name);
        }
    }

    #[test]
    fn a_pre_delay_in_notes_follows_the_tempo() {
        let s = Settings::default().with(PRE, 30.0);
        assert!((s.pre_delay(120.0) - 0.03).abs() < 1e-9);
        let s = s.with(PRE_SYNC, 5.0);
        assert!((s.pre_delay(150.0) - 0.1).abs() < 1e-12);
        assert_eq!(s.with(PRE_SYNC, 8.0).pre_delay(20.0), 1.0, "no longer than there is room for");
        assert_eq!(Settings::default().with(DECAY, f32::NAN), Settings::default());
    }
}
