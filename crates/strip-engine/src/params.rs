//! The parameters: what they are called, their ranges, and their values together.

use dsp_kit::spec::{Shape, Spec};

pub const IN_ON: usize = 0;
pub const IN_GAIN: usize = 1;
pub const IN_FLIP: usize = 2;
pub const HP_SLOPE: usize = 3;
pub const HP_FREQ: usize = 4;
pub const LP_SLOPE: usize = 5;
pub const LP_FREQ: usize = 6;
pub const RESONANCE: usize = 7;
pub const EQ_ON: usize = 8;
pub const LOW_FREQ: usize = 9;
pub const LOW_GAIN: usize = 10;
pub const LOW_WIDTH: usize = 11;
pub const MID1_FREQ: usize = 12;
pub const MID1_GAIN: usize = 13;
pub const MID1_WIDTH: usize = 14;
pub const MID2_FREQ: usize = 15;
pub const MID2_GAIN: usize = 16;
pub const MID2_WIDTH: usize = 17;
pub const HIGH_FREQ: usize = 18;
pub const HIGH_GAIN: usize = 19;
pub const HIGH_WIDTH: usize = 20;
pub const COMP_ON: usize = 21;
pub const ORDER: usize = 22;
pub const THRESHOLD: usize = 23;
pub const RATIO: usize = 24;
pub const KNEE: usize = 25;
pub const ATTACK: usize = 26;
pub const RELEASE: usize = 27;
pub const AUTO_RELEASE: usize = 28;
pub const MAKEUP: usize = 29;
pub const AUTO_MAKEUP: usize = 30;
pub const COMP_MIX: usize = 31;
pub const KEY_HP: usize = 32;
pub const DETECT: usize = 33;
pub const SOURCE: usize = 34;
pub const COLOUR_ON: usize = 35;
pub const SHAPE: usize = 36;
pub const DRIVE: usize = 37;
pub const COLOUR_MIX: usize = 38;
pub const STEREO_ON: usize = 39;
pub const WIDTH: usize = 40;
pub const MONO_ON: usize = 41;
pub const MONO_FREQ: usize = 42;
pub const BALANCE: usize = 43;
pub const LIMIT_ON: usize = 44;
pub const LIMIT_DRIVE: usize = 45;
pub const CEILING: usize = 46;
pub const LIMIT_RELEASE: usize = 47;
pub const OUT_ON: usize = 48;
pub const OUT_GAIN: usize = 49;
// Came later: the list grows only at its end, wherever a section stands in the chain.
pub const SHAPE_ON: usize = 50;
pub const SHAPE_ATTACK: usize = 51;
pub const SHAPE_SUSTAIN: usize = 52;
pub const SHAPE_FROM: usize = 53;
pub const SHAPE_MIX: usize = 54;
pub const TAMER_ON: usize = 55;
pub const TAMER_FREQ: usize = 56;
pub const TAMER_WIDTH: usize = 57;
pub const TAMER_THRESHOLD: usize = 58;
pub const TAMER_RANGE: usize = 59;
pub const TAMER_ATTACK: usize = 60;
pub const TAMER_RELEASE: usize = 61;

/// How many there are.
pub const COUNT: usize = 62;

pub static SLOPES: [&str; 3] = ["Off", "12 dB", "24 dB"];
pub static ORDERS: [&str; 2] = ["EQ first", "Comp first"];
pub static DETECTS: [&str; 2] = ["Peak", "Average"];
pub static SOURCES: [&str; 2] = ["Input", "Key"];
pub static SHAPES: [&str; 3] = ["Tape", "Tube", "Clip"];

/// A ratio from here on holds the level at the threshold.
pub const LIMITING: f64 = 20.0;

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
const OCTAVES: Shape = Shape::Log { decimals: 1, unit: "oct" };

const fn param(
    id: u32, section: &'static str, key: &'static str, name: &'static str, range: (f32, f32, f32), shape: Shape, hint: &'static str,
) -> Param {
    Param { id, section, spec: Spec { key, name, min: range.0, max: range.1, default: range.2, shape, hint } }
}

const fn switch(id: u32, section: &'static str, key: &'static str, name: &'static str, on: bool, hint: &'static str) -> Param {
    param(id, section, key, name, (0.0, 1.0, if on { 1.0 } else { 0.0 }), Shape::Toggle, hint)
}

const fn choice(
    id: u32, section: &'static str, key: &'static str, name: &'static str, labels: &'static [&'static str], hint: &'static str,
) -> Param {
    param(id, section, key, name, (0.0, (labels.len() - 1) as f32, 0.0), Shape::Choice(labels), hint)
}

const IN: &str = "Input";
const EQ: &str = "Equaliser";
const COMP: &str = "Compressor";
const COLOUR: &str = "Colour";
const STEREO: &str = "Stereo";
const LIMIT: &str = "Limiter";
const OUT: &str = "Output";
const BLOWS: &str = "Shape";
const TAMER: &str = "Tamer";

/// In the order of the constants above.
pub static PARAMS: [Param; COUNT] = [
    switch(1, IN, "in_on", "Input On", true, "Gain, polarity and the two filters at the edges."),
    param(2, IN, "in_gain", "Input Gain", (-36.0, 36.0, 0.0), DB, "Level before everything else."),
    switch(3, IN, "in_flip", "Flip Polarity", false, "Turns the wave upside down."),
    choice(4, IN, "hp_slope", "High-pass", &SLOPES, "Takes away what is under its frequency."),
    param(5, IN, "hp_freq", "High-pass Freq", (20.0, 20_000.0, 30.0), HZ, "Where the high-pass begins."),
    choice(6, IN, "lp_slope", "Low-pass", &SLOPES, "Takes away what is over its frequency."),
    param(7, IN, "lp_freq", "Low-pass Freq", (20.0, 20_000.0, 18_000.0), HZ, "Where the low-pass begins."),
    param(8, IN, "resonance", "Filter Resonance", (0.0, 1.0, 0.0), Shape::Percent, "A peak at the edge of both filters, for sweeps."),
    switch(20, EQ, "eq_on", "EQ On", true, "The equaliser's four bands."),
    param(21, EQ, "low_freq", "Low Freq", (20.0, 20_000.0, 100.0), HZ, "Middle of the low shelf."),
    param(22, EQ, "low_gain", "Low Gain", (-18.0, 18.0, 0.0), DB, "Everything under the low shelf."),
    param(23, EQ, "low_width", "Low Width", (0.2, 4.0, 2.0), OCTAVES, "How gently the low shelf rises; narrow makes a bump."),
    param(24, EQ, "mid1_freq", "Low Mid Freq", (20.0, 20_000.0, 400.0), HZ, "Middle of the first bell."),
    param(25, EQ, "mid1_gain", "Low Mid Gain", (-18.0, 18.0, 0.0), DB, "Height of the first bell."),
    param(26, EQ, "mid1_width", "Low Mid Width", (0.2, 4.0, 1.4), OCTAVES, "Width of the first bell."),
    param(27, EQ, "mid2_freq", "High Mid Freq", (20.0, 20_000.0, 2500.0), HZ, "Middle of the second bell."),
    param(28, EQ, "mid2_gain", "High Mid Gain", (-18.0, 18.0, 0.0), DB, "Height of the second bell."),
    param(29, EQ, "mid2_width", "High Mid Width", (0.2, 4.0, 1.4), OCTAVES, "Width of the second bell."),
    param(30, EQ, "high_freq", "High Freq", (20.0, 20_000.0, 9000.0), HZ, "Middle of the high shelf."),
    param(31, EQ, "high_gain", "High Gain", (-18.0, 18.0, 0.0), DB, "Everything over the high shelf."),
    param(32, EQ, "high_width", "High Width", (0.2, 4.0, 2.0), OCTAVES, "How gently the high shelf rises; narrow makes a bump."),
    switch(40, COMP, "comp_on", "Compressor On", false, "Holds back what is loud."),
    choice(41, COMP, "order", "Order", &ORDERS, "Whether the equaliser or the compressor comes first."),
    param(42, COMP, "threshold", "Threshold", (-60.0, 0.0, -18.0), DB, "The level from which it holds back."),
    param(43, COMP, "ratio", "Ratio", (1.0, 20.0, 3.0), Shape::Log { decimals: 1, unit: ": 1" }, "How much it holds back; all the way up it limits."),
    param(44, COMP, "knee", "Knee", (0.0, 24.0, 6.0), DB, "How gradually it begins around the threshold."),
    param(45, COMP, "attack", "Attack", (0.05, 200.0, 10.0), Shape::Log { decimals: 2, unit: "ms" }, "Time to go most of the way down."),
    param(46, COMP, "release", "Release", (5.0, 3000.0, 120.0), MS, "Time to come most of the way back."),
    switch(47, COMP, "auto_release", "Auto Release", false, "Lets go quickly after a peak, slowly after something long."),
    param(48, COMP, "makeup", "Make-up", (0.0, 24.0, 0.0), DB, "Level after the compressor."),
    switch(49, COMP, "auto_makeup", "Auto Make-up", false, "Adds what a loud passage loses; not while the Key ducks."),
    param(50, COMP, "comp_mix", "Compressor Mix", (0.0, 1.0, 1.0), Shape::Percent, "The compressed sound against the untouched one."),
    param(51, COMP, "key_hp", "Detector High-pass", (20.0, 1000.0, 20.0), HZ, "The detector does not hear what is below."),
    choice(52, COMP, "detect", "Detection", &DETECTS, "Whether it follows the peaks or the average level."),
    choice(53, COMP, "source", "Detector Source", &SOURCES, "What it listens to: its input, or the Key input."),
    switch(60, COLOUR, "colour_on", "Colour On", false, "Soft saturation."),
    choice(61, COLOUR, "shape", "Colour Shape", &SHAPES, "Tape rounds off, tube leans to one side, clip cuts."),
    param(62, COLOUR, "drive", "Colour Drive", (0.0, 36.0, 6.0), DB, "How hard it is driven; a normal level stays about where it is."),
    param(63, COLOUR, "colour_mix", "Colour Mix", (0.0, 1.0, 1.0), Shape::Percent, "The coloured sound against the untouched one."),
    switch(70, STEREO, "stereo_on", "Stereo On", true, "Width, mono bass and balance."),
    param(71, STEREO, "width", "Width", (0.0, 2.0, 1.0), Shape::Percent, "0 % is mono, 100 % as it came."),
    switch(72, STEREO, "mono_on", "Mono Bass", false, "Puts everything below a frequency in the middle."),
    param(73, STEREO, "mono_freq", "Mono Below", (30.0, 500.0, 120.0), HZ, "Below this the sound is mono."),
    param(74, STEREO, "balance", "Balance", (-1.0, 1.0, 0.0), Shape::Percent, "Turns down the other side."),
    switch(80, LIMIT, "limit_on", "Limiter On", false, "No peak gets over the ceiling, not even between samples."),
    param(81, LIMIT, "limit_drive", "Limiter Drive", (0.0, 24.0, 0.0), DB, "Pushes the sound against the ceiling: loudness."),
    param(82, LIMIT, "ceiling", "Ceiling", (-24.0, 0.0, -1.0), DB, "The highest true peak it lets out."),
    param(83, LIMIT, "limit_release", "Limiter Release", (5.0, 1000.0, 80.0), MS, "Time to come back after a peak."),
    switch(90, OUT, "out_on", "Output On", true, "The output gain."),
    param(91, OUT, "out_gain", "Output Gain", (-60.0, 24.0, 0.0), DB, "Level after everything else; all the way down is silence."),
    switch(100, BLOWS, "shape_on", "Shape On", false, "Makes the front of each hit and what follows it louder or softer, at any level."),
    param(101, BLOWS, "shape_attack", "Shape Attack", (-12.0, 12.0, 0.0), DB, "The first 10 to 30 ms of each hit."),
    param(102, BLOWS, "shape_sustain", "Shape Sustain", (-18.0, 12.0, 0.0), DB, "What rings on after a hit: down is shorter and drier, up is longer."),
    param(103, BLOWS, "shape_from", "Shape From", (20.0, 5000.0, 20.0), HZ, "Only what is above is heard and shaped; at 20 Hz that is everything."),
    param(104, BLOWS, "shape_mix", "Shape Mix", (0.0, 1.0, 1.0), Shape::Percent, "The shaped sound against the untouched one."),
    switch(110, TAMER, "tamer_on", "Tamer On", false, "A bell that moves only when its own band gets loud: against harsh notes."),
    param(111, TAMER, "tamer_freq", "Tamer Freq", (200.0, 12_000.0, 3200.0), HZ, "Middle of the band it listens to and moves."),
    param(112, TAMER, "tamer_width", "Tamer Width", (0.2, 3.0, 1.0), OCTAVES, "Width of that band."),
    param(113, TAMER, "tamer_threshold", "Tamer Threshold", (-60.0, 0.0, -30.0), DB, "The level within the band from which it moves."),
    param(114, TAMER, "tamer_range", "Tamer Range", (-18.0, 12.0, -6.0), DB, "How far it goes at most; above 0 it lifts what is loud instead."),
    param(115, TAMER, "tamer_attack", "Tamer Attack", (0.1, 50.0, 3.0), Shape::Log { decimals: 1, unit: "ms" }, "Time to go most of the way."),
    param(116, TAMER, "tamer_release", "Tamer Release", (10.0, 500.0, 80.0), MS, "Time to come most of the way back."),
];

/// The place of the parameter with this key.
pub fn index_of(key: &str) -> Option<usize> {
    PARAMS.iter().position(|p| p.spec.key == key)
}

/// A value for every parameter, always within its range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings([f32; COUNT]);

impl Default for Settings {
    /// Lets everything through as it is.
    fn default() -> Self {
        Self(std::array::from_fn(|i| PARAMS[i].spec.default))
    }
}

impl Settings {
    /// Every switch off.
    pub fn off() -> Self {
        [IN_ON, EQ_ON, STEREO_ON, OUT_ON].into_iter().fold(Self::default(), |s, i| s.with(i, 0.0))
    }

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
    pub(crate) fn choice(&self, index: usize) -> usize {
        self.0[index] as usize
    }

    pub fn values(&self) -> &[f32; COUNT] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_matches_its_constants_and_nothing_is_there_twice() {
        for (index, key) in [
            (IN_ON, "in_on"), (RESONANCE, "resonance"), (EQ_ON, "eq_on"), (HIGH_WIDTH, "high_width"), (COMP_ON, "comp_on"), (ORDER, "order"),
            (SOURCE, "source"), (COLOUR_MIX, "colour_mix"), (BALANCE, "balance"), (LIMIT_RELEASE, "limit_release"), (OUT_GAIN, "out_gain"),
            (SHAPE_ON, "shape_on"), (SHAPE_MIX, "shape_mix"), (TAMER_ON, "tamer_on"), (TAMER_RELEASE, "tamer_release"),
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
        let s = Settings::default().with(THRESHOLD, -500.0).with(RATIO, f32::NAN).with(SHAPE, 1.4);
        assert_eq!((s.get(THRESHOLD), s.get(RATIO), s.choice(SHAPE)), (-60.0, 3.0, 1));
        assert!(!Settings::off().on(EQ_ON) && !Settings::off().on(LIMIT_ON));
    }
}
