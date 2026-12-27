//! Every parameter: its id for the host, its key in saved states, its range and how it is shown.
//!
//! Ids and keys are for ever; new parameters get new ones. Ids go by block, in tens.

use dsp_kit::spec::{Shape, Spec};

/// One parameter.
pub struct Param {
    /// Stable CLAP id.
    pub id: u32,
    /// The part of the instrument it belongs to.
    pub block: &'static str,
    pub spec: Spec,
}

const fn spec(key: &'static str, name: &'static str, range: [f32; 3], shape: Shape, hint: &'static str) -> Spec {
    Spec { key, name, min: range[0], max: range[1], default: range[2], shape, hint }
}

const fn bar(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    spec(key, name, [0.0, 8.0, default], Shape::Steps, hint)
}

const fn switch(key: &'static str, name: &'static str, on: bool, hint: &'static str) -> Spec {
    spec(key, name, [0.0, 1.0, if on { 1.0 } else { 0.0 }], Shape::Toggle, hint)
}

const fn one_of(key: &'static str, name: &'static str, labels: &'static [&'static str], default: f32, hint: &'static str) -> Spec {
    spec(key, name, [0.0, labels.len() as f32 - 1.0, default], Shape::Choice(labels), hint)
}

const fn hz(decimals: u8) -> Shape {
    Shape::Log { decimals, unit: "Hz" }
}

const MS: Shape = Shape::Log { decimals: 0, unit: "ms" };
const RPM: Shape = Shape::Log { decimals: 0, unit: "rpm" };

pub const MODELS: &[&str] = &["Tonewheel", "Combo"];
pub const VIBRATOS: &[&str] = &["Off", "V1", "V2", "V3", "C1", "C2", "C3"];
pub const SPEEDS: &[&str] = &["Brake", "Slow", "Fast"];

macro_rules! table {
    ($($name:ident = $id:literal, $block:literal, $spec:expr;)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        enum Index { $($name),* }
        $(pub const $name: usize = Index::$name as usize;)*
        /// Every parameter. The constants of this module are the places in it.
        pub static TABLE: [Param; PARAMS] = [$(Param { id: $id, block: $block, spec: $spec }),*];
        /// How many there are.
        pub const PARAMS: usize = [$($id),*].len();
    };
}

table! {
    MODEL = 1, "Organ", one_of("model", "Model", MODELS, 0.0, "Turning wheels, or the transistors of the sixties.");
    BAR_16 = 10, "Drawbars", bar("bar_16", "16'", 8.0, "An octave under the key.");
    BAR_5 = 11, "Drawbars", bar("bar_5_1_3", "5 1/3'", 8.0, "A fifth over the key: the hollow in the middle.");
    BAR_8 = 12, "Drawbars", bar("bar_8", "8'", 8.0, "The key as it is written.");
    BAR_4 = 13, "Drawbars", bar("bar_4", "4'", 0.0, "An octave over it.");
    BAR_2_2_3 = 14, "Drawbars", bar("bar_2_2_3", "2 2/3'", 0.0, "An octave and a fifth over it.");
    BAR_2 = 15, "Drawbars", bar("bar_2", "2'", 0.0, "Two octaves over it.");
    BAR_1_3_5 = 16, "Drawbars", bar("bar_1_3_5", "1 3/5'", 0.0, "Two octaves and a major third over it.");
    BAR_1_1_3 = 17, "Drawbars", bar("bar_1_1_3", "1 1/3'", 0.0, "Two octaves and a fifth over it.");
    BAR_1 = 18, "Drawbars", bar("bar_1", "1'", 0.0, "Three octaves over it. Silent while the percussion is on: they share a contact.");
    LEAK = 20, "Organ", spec("leak", "Leakage", [0.0, 1.0, 0.25], Shape::Percent, "How much of the wheels next door is heard through the wiring.");
    CLICK = 21, "Organ", spec("click", "Key Click", [0.0, 1.0, 0.35], Shape::Percent, "How hard the contacts under the keys close.");
    PERC_ON = 30, "Percussion", switch("perc_on", "Percussion", false, "A harmonic that dies away, struck by the first key of a phrase.");
    PERC_HARMONIC = 31, "Percussion", one_of("perc_harmonic", "Percussion Harmonic", &["Second", "Third"], 0.0, "An octave over the key, or an octave and a fifth.");
    PERC_DECAY = 32, "Percussion", one_of("perc_decay", "Percussion Decay", &["Slow", "Fast"], 1.0, "How long it rings.");
    PERC_VOLUME = 33, "Percussion", one_of("perc_volume", "Percussion Volume", &["Normal", "Soft"], 0.0, "Normal is louder and pushes the drawbars back a little.");
    PERC_EVERY = 34, "Percussion", switch("perc_every", "Percussion On Every Key", false, "Off, as on the instrument: only a key struck while no other is down.");
    PERC_AMOUNT = 35, "Percussion", spec("perc_amount", "Percussion Amount", [0.0, 2.0, 1.0], Shape::Percent, "A trimmer that the instrument hides inside.");
    VIBRATO = 40, "Vibrato", one_of("vibrato", "Vibrato", VIBRATOS, 0.0, "The scanner: three depths, and the same with the straight sound beside it.");
    TAB_16 = 50, "Combo", bar("tab_16", "Tab 16'", 0.0, "An octave under the key.");
    TAB_8 = 51, "Combo", bar("tab_8", "Tab 8'", 8.0, "The key as it is written.");
    TAB_4 = 52, "Combo", bar("tab_4", "Tab 4'", 6.0, "An octave over it.");
    TAB_MIX = 53, "Combo", bar("tab_mix", "Tab Mixture", 4.0, "Four high ranks on one tab: 2 2/3, 2, 1 3/5 and 1.");
    REED = 54, "Combo", spec("combo_reed", "Reed", [0.0, 1.0, 0.7], Shape::Percent, "From the round flute filter to the bright reed one.");
    COMBO_VIB = 55, "Combo", switch("combo_vibrato", "Combo Vibrato", false, "One slow oscillator that pulls all twelve at once.");
    COMBO_RATE = 56, "Combo", spec("combo_rate", "Combo Vibrato Rate", [3.0, 10.0, 6.3], hz(1), "How fast it shakes.");
    COMBO_DEPTH = 57, "Combo", spec("combo_depth", "Combo Vibrato Depth", [0.0, 60.0, 16.0], Shape::Linear { decimals: 0, unit: "ct" }, "How far, in hundredths of a semitone.");
    COMBO_DRIFT = 58, "Combo", spec("combo_drift", "Combo Drift", [0.0, 1.0, 0.3], Shape::Percent, "How far the twelve oscillators have wandered since they were last tuned.");
    ATTACK = 60, "Shape", spec("env_attack", "Attack", [1.0, 3000.0, 1.0], MS, "At the shortest the contact alone starts the note.");
    DECAY = 61, "Shape", spec("env_decay", "Decay", [10.0, 5000.0, 400.0], MS, "How fast the note falls to where it is held.");
    SUSTAIN = 62, "Shape", spec("env_sustain", "Sustain", [0.0, 1.0, 1.0], Shape::Percent, "How much is left while the key stays down. All of it, on an organ.");
    RELEASE = 63, "Shape", spec("env_release", "Release", [5.0, 5000.0, 5.0], MS, "At the shortest the contact alone ends the note.");
    VELOCITY = 64, "Shape", spec("velocity", "Velocity", [0.0, 1.0, 0.0], Shape::Percent, "How much a soft touch is softer. An organ does not care.");
    DRIVE_ON = 70, "Preamp", switch("drive_on", "Preamp Drive", true, "The valves.");
    DRIVE = 71, "Preamp", spec("drive", "Drive", [0.0, 1.0, 0.2], Shape::Percent, "How hard they are driven. The swell pedal comes before them.");
    TONE = 72, "Preamp", spec("tone", "Tone", [-1.0, 1.0, 0.0], Shape::Percent, "Darker to the left, brighter to the right.");
    SWELL = 73, "Preamp", spec("swell", "Swell", [0.0, 1.0, 1.0], Shape::Percent, "The pedal. Its lows stay a little longer than its highs.");
    LOW_CUT = 74, "Preamp", spec("low_cut", "Low Cut", [20.0, 1000.0, 20.0], hz(0), "Takes the lows away, to leave the bass its room.");
    HIGH_CUT = 75, "Preamp", spec("high_cut", "High Cut", [500.0, 20000.0, 20000.0], hz(0), "Takes the highs away.");
    ROTARY_ON = 80, "Rotary", switch("rotary_on", "Rotary Speaker", true, "The box with the turning horn and drum.");
    ROTARY_SPEED = 81, "Rotary", one_of("rotary_speed", "Rotary Speed", SPEEDS, 1.0, "Both rotors take their time to get there. The modulation wheel moves it too.");
    HORN_SLOW = 82, "Rotary", spec("horn_slow", "Horn Slow", [10.0, 150.0, 48.0], RPM, "Turns of the horn in a minute, at Slow.");
    HORN_FAST = 83, "Rotary", spec("horn_fast", "Horn Fast", [150.0, 700.0, 400.0], RPM, "Turns of the horn in a minute, at Fast.");
    DRUM_SLOW = 84, "Rotary", spec("drum_slow", "Drum Slow", [10.0, 150.0, 40.0], RPM, "Turns of the drum in a minute, at Slow.");
    DRUM_FAST = 85, "Rotary", spec("drum_fast", "Drum Fast", [150.0, 700.0, 342.0], RPM, "Turns of the drum in a minute, at Fast.");
    INERTIA = 86, "Rotary", spec("rotary_inertia", "Inertia", [0.25, 4.0, 1.0], Shape::LogPercent, "How heavy the rotors are: how long they take from one speed to the other.");
    CROSSOVER = 87, "Rotary", spec("rotary_crossover", "Crossover", [300.0, 2000.0, 800.0], hz(0), "Over it the horn plays, under it the drum.");
    BALANCE = 88, "Rotary", spec("rotary_balance", "Horn And Drum", [-1.0, 1.0, 0.0], Shape::Percent, "More of the drum to the left, more of the horn to the right.");
    DISTANCE = 89, "Rotary", spec("mic_distance", "Microphone Distance", [0.25, 3.0, 0.6], Shape::Log { decimals: 2, unit: "m" }, "Near ones hear the rotors pass, far ones the whole box.");
    SPREAD = 90, "Rotary", spec("mic_spread", "Microphone Spread", [0.0, 180.0, 110.0], Shape::Linear { decimals: 0, unit: "deg" }, "The angle between the two.");
    VOLUME = 100, "Master", spec("volume", "Volume", [-60.0, 12.0, 0.0], Shape::Linear { decimals: 1, unit: "dB" }, "What leaves the instrument.");
    TUNE = 101, "Master", spec("tune", "Tune", [-12.0, 12.0, 0.0], Shape::Linear { decimals: 2, unit: "st" }, "The speed of the motor.");
    BEND = 102, "Master", spec("bend_range", "Bend Range", [0.0, 24.0, 2.0], Shape::Steps, "How far the pitch wheel goes, in semitones.");
}

/// How many drawbars the tonewheel organ has, and tabs the combo.
pub const BARS: usize = 9;
pub const TABS: usize = 4;

/// A value for each parameter, by its place in [`TABLE`].
pub type Values = [f32; PARAMS];

/// Every parameter at its default.
pub fn defaults() -> Values {
    std::array::from_fn(|i| TABLE[i].spec.default)
}

/// The place of the parameter with this key.
pub fn index(key: &str) -> Option<usize> {
    TABLE.iter().position(|p| p.spec.key == key)
}

/// What is not a number becomes the default, what is out of range its nearest end.
pub fn sanitize(values: &mut Values) {
    for (v, p) in values.iter_mut().zip(&TABLE) {
        *v = p.spec.sanitize(*v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_and_keys_are_unique_and_defaults_are_in_range() {
        let ids: HashSet<_> = TABLE.iter().map(|p| p.id).collect();
        let keys: HashSet<_> = TABLE.iter().map(|p| p.spec.key).collect();
        assert_eq!((ids.len(), keys.len()), (PARAMS, PARAMS));
        for p in &TABLE {
            assert_eq!(p.spec.sanitize(p.spec.default), p.spec.default, "{}", p.spec.key);
            assert!(!p.spec.hint.is_empty());
        }
    }

    #[test]
    fn saved_songs_find_these_parameters_for_ever() {
        // Changing any of these breaks songs: a tracker column writes to the id, a song to the key.
        let wanted = [(MODEL, 1, "model"), (BAR_16, 10, "bar_16"), (BAR_1, 18, "bar_1"), (PERC_ON, 30, "perc_on"), (VIBRATO, 40, "vibrato")];
        let more = [(SWELL, 73, "swell"), (ROTARY_SPEED, 81, "rotary_speed"), (VOLUME, 100, "volume"), (BEND, 102, "bend_range")];
        for (place, id, key) in wanted.into_iter().chain(more) {
            assert_eq!((TABLE[place].id, TABLE[place].spec.key), (id, key));
            assert_eq!(index(key), Some(place));
        }
        assert_eq!((BAR_1 - BAR_16 + 1, TAB_MIX - TAB_16 + 1), (BARS, TABS));
    }
}
