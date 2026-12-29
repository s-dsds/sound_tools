//! The parameters: what they are called, their ranges, and their values together.

use dsp_kit::spec::{Shape, Spec};

pub const TRIGGER: usize = 0;
pub const EVERY: usize = 1;
pub const SHIFT: usize = 2;
pub const THRESHOLD: usize = 3;
pub const LISTEN_LOW: usize = 4;
pub const LISTEN_HIGH: usize = 5;
pub const WAIT: usize = 6;
pub const BY_LEVEL: usize = 7;
pub const SPLIT_ON: usize = 8;
pub const SPLIT: usize = 9;
pub const FALL: usize = 10;
pub const LENGTHS: usize = 11;
/// The places of a band's own parameters.
pub const LOW: Band = Band { depth: 12, stay: 13, back: 14, stay_beats: 15, back_beats: 16, bend: 17 };
pub const HIGH: Band = Band { depth: 18, stay: 19, back: 20, stay_beats: 21, back_beats: 22, bend: 23 };
pub const BANDS: [Band; 2] = [LOW, HIGH];
pub const MIX: usize = 24;

/// How many there are.
pub const COUNT: usize = 25;

#[derive(Clone, Copy, Debug)]
pub struct Band {
    pub depth: usize,
    pub stay: usize,
    pub back: usize,
    pub stay_beats: usize,
    pub back_beats: usize,
    pub bend: usize,
}

pub static TRIGGERS: [&str; 4] = ["Key", "Beat", "Both", "Notes"];
pub static EVERIES: [&str; 6] = ["1/16", "1/8T", "1/8", "1/4", "1/2", "1 bar"];
/// The same in beats (quarter notes).
pub const EVERY_BEATS: [f64; 6] = [0.25, 1.0 / 3.0, 0.5, 1.0, 2.0, 4.0];
pub static UNITS: [&str; 2] = ["Milliseconds", "Beats"];

/// A depth from here on is silence.
pub const SILENT: f64 = 60.0;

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
const MS: Shape = Shape::Linear { decimals: 0, unit: "ms" };
const LOG_MS: Shape = Shape::Log { decimals: 0, unit: "ms" };
const BEATS: Shape = Shape::Linear { decimals: 3, unit: "beats" };
const LOG_BEATS: Shape = Shape::Log { decimals: 3, unit: "beats" };

const fn param(
    id: u32, section: &'static str, key: &'static str, name: &'static str, range: (f32, f32, f32), shape: Shape, hint: &'static str,
) -> Param {
    Param { id, section, spec: Spec { key, name, min: range.0, max: range.1, default: range.2, shape, hint } }
}

const fn choice(
    id: u32, section: &'static str, key: &'static str, name: &'static str, labels: &'static [&'static str], default: f32,
    hint: &'static str,
) -> Param {
    param(id, section, key, name, (0.0, (labels.len() - 1) as f32, default), Shape::Choice(labels), hint)
}

const WHEN: &str = "Trigger";
const SHAPE: &str = "Shape";
const LO: &str = "Low Band";
const HI: &str = "High Band";
const OUT: &str = "Output";

/// In the order of the constants above.
pub static PARAMS: [Param; COUNT] = [
    choice(1, WHEN, "trigger", "Trigger", &TRIGGERS, 0.0, "What starts a duck: a hit in the Key input, the beat of the song, both of these, or every note that comes in."),
    choice(2, WHEN, "every", "Every", &EVERIES, 3.0, "How often the beat ducks. A bar is four beats."),
    param(3, WHEN, "shift", "Beat Shift", (0.0, 15.0, 0.0), Shape::Steps, "Moves the beat's ducks later, in sixteenths: 4 with 1/2 is beats 2 and 4."),
    param(4, WHEN, "threshold", "Threshold", (-60.0, 0.0, -36.0), DB, "A hit whose first moment stays under this level is not heard."),
    param(5, WHEN, "listen_low", "Listen Low", (20.0, 20_000.0, 40.0), HZ, "The key is heard from this frequency on."),
    param(6, WHEN, "listen_high", "Listen High", (20.0, 20_000.0, 200.0), HZ, "The key is heard up to this frequency."),
    param(7, WHEN, "wait", "Wait", (20.0, 500.0, 40.0), LOG_MS, "The key is not heard for this long after a hit. Notes all count."),
    param(8, WHEN, "by_level", "By Level", (0.0, 1.0, 0.0), Shape::Percent, "How much less a soft hit or a soft note ducks. At 0 % all are the same."),
    param(10, SHAPE, "split_on", "Split On", (0.0, 1.0, 1.0), Shape::Toggle, "Two bands. Off: one, with what the low band is set to."),
    param(11, SHAPE, "split", "Split", (80.0, 500.0, 150.0), HZ, "Where the low band ends and the high band begins."),
    param(12, SHAPE, "fall", "Fall", (0.5, 20.0, 3.0), Shape::Log { decimals: 1, unit: "ms" }, "Time to go down, for both bands."),
    choice(13, SHAPE, "lengths", "Lengths In", &UNITS, 0.0, "Whether Stay and Back are told in milliseconds, or in beats that follow the tempo."),
    param(20, LO, "low_depth", "Low Depth", (0.0, 60.0, 60.0), DB, "How far the low band goes down; all the way up is silence."),
    param(21, LO, "low_stay", "Low Stay", (0.0, 300.0, 20.0), MS, "How long the low band stays down."),
    param(22, LO, "low_back", "Low Back", (10.0, 1000.0, 90.0), LOG_MS, "How long the low band takes to come back."),
    param(23, LO, "low_stay_beats", "Low Stay Beats", (0.0, 2.0, 0.0625), BEATS, "The same in beats, when lengths are in beats."),
    param(24, LO, "low_back_beats", "Low Back Beats", (0.03125, 4.0, 0.25), LOG_BEATS, "The same in beats, when lengths are in beats."),
    param(25, LO, "low_bend", "Low Bend", (-1.0, 1.0, 0.3), Shape::Percent, "Under zero the low band is quickly back, over zero late."),
    param(30, HI, "high_depth", "High Depth", (0.0, 60.0, 5.0), DB, "How far the high band goes down; all the way up is silence."),
    param(31, HI, "high_stay", "High Stay", (0.0, 300.0, 5.0), MS, "How long the high band stays down."),
    param(32, HI, "high_back", "High Back", (10.0, 1000.0, 120.0), LOG_MS, "How long the high band takes to come back."),
    param(33, HI, "high_stay_beats", "High Stay Beats", (0.0, 2.0, 0.0), BEATS, "The same in beats, when lengths are in beats."),
    param(34, HI, "high_back_beats", "High Back Beats", (0.03125, 4.0, 0.375), LOG_BEATS, "The same in beats, when lengths are in beats."),
    param(35, HI, "high_bend", "High Bend", (-1.0, 1.0, 0.0), Shape::Percent, "Under zero the high band is quickly back, over zero late."),
    param(40, OUT, "mix", "Mix", (0.0, 1.0, 1.0), Shape::Percent, "The ducked sound against the untouched one."),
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

    /// Stay and Back of a band are told in beats.
    pub fn in_beats(&self) -> bool {
        self.on(LENGTHS)
    }

    /// What a band is multiplied with at the bottom of a duck.
    pub fn floor(&self, band: usize) -> f64 {
        floor(self.get(BANDS[band].depth))
    }
}

/// The gain at this depth in dB: at the end of the scale nothing at all.
pub(crate) fn floor(depth: f64) -> f64 {
    if depth >= SILENT {
        0.0
    } else {
        strip_engine::gain(-depth)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_matches_its_constants_and_nothing_is_there_twice() {
        for (index, key) in [
            (TRIGGER, "trigger"), (SHIFT, "shift"), (BY_LEVEL, "by_level"), (SPLIT, "split"), (LENGTHS, "lengths"), (LOW.depth, "low_depth"),
            (LOW.back, "low_back"), (LOW.stay_beats, "low_stay_beats"), (LOW.bend, "low_bend"), (HIGH.depth, "high_depth"),
            (HIGH.stay, "high_stay"), (HIGH.back_beats, "high_back_beats"), (HIGH.bend, "high_bend"), (MIX, "mix"),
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
    fn settings_stay_in_range_and_the_end_of_a_depth_is_silence() {
        let s = Settings::default().with(THRESHOLD, -500.0).with(WAIT, f32::NAN).with(EVERY, 1.4).with(HIGH.depth, 6.0);
        assert_eq!((s.get(THRESHOLD), s.get(WAIT), s.choice(EVERY)), (-60.0, 40.0, 1));
        assert!(s.floor(0) == 0.0 && (s.floor(1) - 0.501).abs() < 0.001);
    }
}
