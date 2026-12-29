//! The parameters: what they are called, their ranges, and their values together.

use dsp_kit::spec::{Shape, Spec};

pub const ON: usize = 0;
pub const IN_GAIN: usize = 1;
pub const BANDS_ON: usize = 2;
pub const AMOUNT: usize = 3;
pub const LOW_SPLIT: usize = 4;
pub const HIGH_SPLIT: usize = 5;
pub const HOLD_RATIO: usize = 6;
pub const ATTACK: usize = 7;
pub const BAND_RELEASE: usize = 8;
/// These for low, middle and high.
pub const HOLD_AT: [usize; 3] = [9, 10, 11];
pub const LIFT_AT: [usize; 3] = [12, 13, 14];
pub const LIFT: [usize; 3] = [15, 16, 17];
pub const BAND_GAIN: [usize; 3] = [18, 19, 20];
pub const WIDTH: [usize; 3] = [21, 22, 23];
pub const MONO_ON: usize = 24;
pub const MONO_BELOW: usize = 25;
pub const CLIP_ON: usize = 26;
pub const CLIP_ABOVE: usize = 27;
pub const LIMIT_ON: usize = 28;
pub const DRIVE: usize = 29;
pub const CEILING: usize = 30;
pub const RELEASE: usize = 31;
pub const TARGET: usize = 32;
pub const OUT_GAIN: usize = 33;

/// How many there are.
pub const COUNT: usize = 34;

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
const LUFS: Shape = Shape::Linear { decimals: 1, unit: "LUFS" };

const fn param(
    id: u32, section: &'static str, key: &'static str, name: &'static str, range: (f32, f32, f32), shape: Shape, hint: &'static str,
) -> Param {
    Param { id, section, spec: Spec { key, name, min: range.0, max: range.1, default: range.2, shape, hint } }
}

const fn switch(id: u32, section: &'static str, key: &'static str, name: &'static str, on: bool, hint: &'static str) -> Param {
    param(id, section, key, name, (0.0, 1.0, if on { 1.0 } else { 0.0 }), Shape::Toggle, hint)
}

const ALL: &str = "Whole";
const BANDS: &str = "Bands";
const BASS: &str = "Bass";
const CLIP: &str = "Clipper";
const LIMIT: &str = "Limiter";
const OUT: &str = "Output";

const HOLD: (f32, f32, f32) = (-48.0, 0.0, -18.0);
const UNDER: (f32, f32, f32) = (-60.0, -12.0, -36.0);
const UP: (f32, f32, f32) = (0.0, 12.0, 3.0);
const LEVEL: (f32, f32, f32) = (-12.0, 12.0, 0.0);
const SIDES: (f32, f32, f32) = (0.0, 2.0, 1.0);

const HOLD_HINT: &str = "Over this level the band is held down.";
const UNDER_HINT: &str = "Under this level the band is lifted; what is nearly silent is not.";
const UP_HINT: &str = "The most the band is lifted, before Amount.";
const LEVEL_HINT: &str = "Level of the band, whatever it is held or lifted.";
const SIDES_HINT: &str = "Width of the band: 0 % is mono, 100 % as it came.";

/// In the order of the constants above.
pub static PARAMS: [Param; COUNT] = [
    switch(1, ALL, "on", "On", true, "Off, everything passes as it came."),
    param(2, ALL, "in_gain", "Input Gain", (-24.0, 24.0, 0.0), DB, "Level before everything else: how the bands see the sound."),
    switch(10, BANDS, "bands_on", "Bands On", false, "Three bands, each held and lifted by itself."),
    param(11, BANDS, "amount", "Amount", (0.0, 1.0, 0.5), Shape::Percent, "How much of the holding and lifting is done."),
    param(12, BANDS, "low_split", "Low Split", (60.0, 400.0, 150.0), HZ, "Between the low and the middle band."),
    param(13, BANDS, "high_split", "High Split", (1000.0, 10_000.0, 3500.0), HZ, "Between the middle and the high band."),
    param(14, BANDS, "hold_ratio", "Hold Ratio", (1.0, 10.0, 2.5), Shape::Log { decimals: 1, unit: ": 1" }, "How much a loud band is held down."),
    param(15, BANDS, "attack", "Attack", (0.5, 50.0, 8.0), Shape::Log { decimals: 1, unit: "ms" }, "Time to go down when a band gets louder."),
    param(16, BANDS, "band_release", "Band Release", (20.0, 800.0, 120.0), MS, "Time to come back: twice this in the low band, half in the high one."),
    param(20, BANDS, "low_hold_at", "Low Hold At", HOLD, DB, HOLD_HINT),
    param(21, BANDS, "mid_hold_at", "Mid Hold At", HOLD, DB, HOLD_HINT),
    param(22, BANDS, "high_hold_at", "High Hold At", HOLD, DB, HOLD_HINT),
    param(23, BANDS, "low_lift_at", "Low Lift At", UNDER, DB, UNDER_HINT),
    param(24, BANDS, "mid_lift_at", "Mid Lift At", UNDER, DB, UNDER_HINT),
    param(25, BANDS, "high_lift_at", "High Lift At", UNDER, DB, UNDER_HINT),
    param(26, BANDS, "low_lift", "Low Lift", UP, DB, UP_HINT),
    param(27, BANDS, "mid_lift", "Mid Lift", UP, DB, UP_HINT),
    param(28, BANDS, "high_lift", "High Lift", UP, DB, UP_HINT),
    param(29, BANDS, "low_gain", "Low Gain", LEVEL, DB, LEVEL_HINT),
    param(30, BANDS, "mid_gain", "Mid Gain", LEVEL, DB, LEVEL_HINT),
    param(31, BANDS, "high_gain", "High Gain", LEVEL, DB, LEVEL_HINT),
    param(32, BANDS, "low_width", "Low Width", SIDES, Shape::Percent, SIDES_HINT),
    param(33, BANDS, "mid_width", "Mid Width", SIDES, Shape::Percent, SIDES_HINT),
    param(34, BANDS, "high_width", "High Width", SIDES, Shape::Percent, SIDES_HINT),
    switch(40, BASS, "mono_on", "Mono On", false, "Takes the difference between the sides out of the bass; works without the bands too."),
    param(41, BASS, "mono_below", "Mono Below", (40.0, 300.0, 110.0), HZ, "Below this the sound is mono."),
    switch(50, CLIP, "clip_on", "Clip On", false, "Cuts the tips of the wave, so that the limiter has less to do."),
    param(51, CLIP, "clip_above", "Clip Above", (0.0, 9.0, 2.0), DB, "How far over the ceiling the clipper cuts: less is louder and dirtier."),
    switch(60, LIMIT, "limit_on", "Limit On", true, "No peak gets over the ceiling, not even between samples."),
    param(61, LIMIT, "drive", "Drive", (0.0, 18.0, 0.0), DB, "Pushes the sound into the clipper and the limiter: loudness. Nothing while both are off."),
    param(62, LIMIT, "ceiling", "Ceiling", (-12.0, 0.0, -1.0), DB, "The highest true peak the limiter lets out."),
    param(63, LIMIT, "release", "Release", (10.0, 500.0, 40.0), MS, "Time to come back after a peak: short is louder, long is cleaner."),
    param(70, OUT, "target", "Target", (-20.0, -6.0, -12.0), LUFS, "What the meter compares the loudness with. It changes nothing in the sound."),
    param(80, OUT, "out_gain", "Output Gain", (-24.0, 12.0, 0.0), DB, "Level after the limiter: over 0 dB it lifts the ceiling too."),
];

/// The place of the parameter with this key.
pub fn index_of(key: &str) -> Option<usize> {
    PARAMS.iter().position(|p| p.spec.key == key)
}

/// A value for every parameter, always within its range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings([f32; COUNT]);

impl Default for Settings {
    /// The limiter alone, not pushed: what stays under the ceiling passes as it is.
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

    pub fn values(&self) -> &[f32; COUNT] {
        &self.0
    }

    /// What drive there is: it belongs to the clipper and the limiter.
    pub(crate) fn drive(&self) -> f64 {
        if self.on(CLIP_ON) || self.on(LIMIT_ON) { self.get(DRIVE) } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_matches_its_constants_and_nothing_is_there_twice() {
        for (index, key) in [
            (ON, "on"), (IN_GAIN, "in_gain"), (AMOUNT, "amount"), (HOLD_RATIO, "hold_ratio"), (BAND_RELEASE, "band_release"),
            (HOLD_AT[0], "low_hold_at"), (LIFT_AT[1], "mid_lift_at"), (LIFT[2], "high_lift"), (BAND_GAIN[0], "low_gain"),
            (WIDTH[2], "high_width"), (MONO_BELOW, "mono_below"), (CLIP_ABOVE, "clip_above"), (DRIVE, "drive"), (CEILING, "ceiling"),
            (RELEASE, "release"), (TARGET, "target"), (OUT_GAIN, "out_gain"),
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
    fn settings_stay_in_range() {
        let s = Settings::default().with(DRIVE, 500.0).with(CEILING, f32::NAN).with(CLIP_ON, 0.7);
        assert_eq!((s.get(DRIVE), s.get(CEILING), s.on(CLIP_ON)), (18.0, -1.0, true));
        assert_eq!(s.with(CLIP_ON, 0.0).with(LIMIT_ON, 0.0).drive(), 0.0);
    }
}
