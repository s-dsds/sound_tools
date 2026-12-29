//! Every parameter of the four instruments and of the effect, as one flat table.
//!
//! All share one table, so the engine has one index for each thing; an instrument only shows
//! the parameters that mean something on it ([`exposed`]), with its own defaults and lists
//! ([`table`]). A parameter's index is `BLOCK.at(offset)`, for example `WAH.at(wah::PEDAL)`.
//! Indices may change between versions; ids and keys may not. New parameters go at the END of
//! their block (each block has [`Block::IDS`] ids to grow into); lists only grow at their end.

use crate::kind::Kind;
use crate::rig::{Knobs, BOXES};
use dsp_kit::rates::{RATE_1_16, RATE_1_4, RATE_1_8, RATE_LABELS};
use dsp_kit::spec::{Shape, Spec};
use std::sync::LazyLock;

const fn pct(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default, shape: Shape::Percent, hint }
}
const fn on(key: &'static str, name: &'static str, default: bool, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default: default as u8 as f32, shape: Shape::Toggle, hint }
}
const fn pick(key: &'static str, name: &'static str, labels: &'static [&'static str], default: usize, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: (labels.len() - 1) as f32, default: default as f32, shape: Shape::Choice(labels), hint }
}
const fn steps(key: &'static str, name: &'static str, min: f32, max: f32, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Steps, hint }
}
const fn lin(key: &'static str, name: &'static str, (min, max, default): (f32, f32, f32), unit: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Linear { decimals: 1, unit }, hint }
}
const fn log(key: &'static str, name: &'static str, (min, max, default): (f32, f32, f32), decimals: u8, unit: &'static str, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape: Shape::Log { decimals, unit }, hint }
}

/// Offsets inside a block, in table order.
macro_rules! offsets {
    ($($name:ident),+ $(,)?) => { offsets!(@ 0usize; $($name),+); };
    (@ $n:expr; $name:ident $(, $rest:ident)*) => { pub const $name: usize = $n; offsets!(@ $n + 1; $($rest),*); };
    (@ $n:expr;) => { pub const COUNT: usize = $n; };
}

/// How the player plays.
pub mod play {
    use super::*;
    offsets!(STYLE, LATCH, TOUCH, VELOCITY, LEGATO, SLIDE, VIBRATO, VIB_RATE, WHEEL, PRESS, BEND, HUMAN, NOISE, NECK, TUNE, RIGHT_KEYS, SOFT, HARD, HAND, PICK, DEAD);
    pub const LEGATOS: [&str; 4] = ["Off", "Hammer", "Slide", "By interval"];
    /// What the mod wheel and key pressure do. The last one moves what the rig says: see `rig::Grip`.
    pub const TARGETS: [&str; 7] = ["Nothing", "Vibrato", "Wah", "Mute", "Tone", "Dig", "Rig"];
    pub const RIGHT: [&str; 3] = ["Off", "Strokes", "Patterns"];
    pub const HANDS: [&str; 2] = ["Fingers", "Slap"];
    pub const PICKS: [&str; 2] = ["Felt", "Plastic"];
    pub const SPECS: [Spec; COUNT] = [
        pick("style", "Style", &["Finger"], 0, "How notes are played when no style key is held."),
        on("latch", "Latch Styles", false, "Off: a style lasts while its key is held. On: it stays until the next one."),
        on("touch", "Touch", true, "Your touch picks the style: very soft notes are ghosts, very hard ones dig in."),
        pct("velocity", "Velocity", 0.7, "How much your touch changes loudness and tone."),
        pick("legato", "Legato", &LEGATOS, 3, "What overlapping notes do. By interval: hammer the near ones, slide to the far ones."),
        log("slide", "Slide Time", (10.0, 1000.0, 90.0), 0, "ms", "How long a slide takes."),
        pct("vibrato", "Vibrato", 0.0, "How wide the vibrato is. The wheel adds to it."),
        log("vib_rate", "Vibrato Rate", (2.0, 9.0, 5.0), 1, "Hz", "How fast the vibrato is."),
        pick("wheel", "Wheel", &TARGETS, 1, "What the mod wheel does."),
        pick("press", "Pressure", &TARGETS, 1, "What pressing harder on held keys does."),
        steps("bend", "Bend Range", 1.0, 24.0, 2.0, "Semitones of the pitch wheel."),
        pct("human", "Human", 0.35, "Small differences of timing, touch and place, so no two notes are the same."),
        pct("noise", "Noises", 0.4, "Finger squeaks, knocks, fret clicks and hands coming off the strings."),
        steps("neck", "Neck Position", 0.0, 12.0, 0.0, "Where on the neck the hand likes to be: low frets ring open and bright, high ones are fat and dark."),
        lin("tune", "Tune", (415.0, 466.0, 440.0), "Hz", "Tuning of A4."),
        pick("right_keys", "Right Hand Keys", &RIGHT, 1, "The keys from C6 up. Strokes: they strike what the left hand holds. Patterns: they pick the groove."),
        pct("soft", "Ghosts Under", 0.225, "Keys touched softer than this are ghosts."),
        pct("hard", "Accents Over", 0.94, "Keys struck harder than this dig in, if the style can."),
        pick("hand", "Right Hand", &HANDS, 0, "Fingers pull the strings. Slap: the thumb is thrown on them at the end of the neck, hard keys and Stop pop them."),
        pick("pick", "Pick", &PICKS, 0, "What the style Pick is played with: soft felt, or hard plastic."),
        pct("dead", "Dead Strokes", 0.0, "How much of their force ghosts and scratches keep when you touch softly. At 0 they follow the touch like every other note."),
    ];
}

/// Basses only.
pub mod bass {
    use super::*;
    offsets!(VOICES, CHORD);
    pub const VOICES_LABELS: [&str; 2] = ["One at a time", "Several"];
    pub const SPECS: [Spec; COUNT] = [
        pick("voices", "Notes", &VOICES_LABELS, 0, "One at a time, or double stops and chords."),
        pick("chord", "Chord", &super::chord::QUALITIES, 1, "What grooves play over when you hold a single key. Hold a chord to say it yourself."),
    ];
}

/// Guitars only.
pub mod chord {
    use super::*;
    offsets!(KEYS, QUALITY, KEY, SCALE, STRINGS, STRUM, DIRECTION, ACCENT);
    pub const KEYS_LABELS: [&str; 4] = ["As played", "One finger", "In key", "Single notes"];
    pub const QUALITIES: [&str; 14] =
        ["Major", "Minor", "7", "m7", "maj7", "9", "m9", "6", "m6", "13", "7#9", "sus4", "dim", "5"];
    pub const NOTES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
    pub const SCALES: [&str; 6] = ["Major", "Minor", "Dorian", "Mixolydian", "Harmonic minor", "Phrygian"];
    pub const SETS: [&str; 5] = ["Top 3", "Top 4", "Middle 4", "Low 4", "All 6"];
    pub const DIRECTIONS: [&str; 4] = ["Alternate", "By beat", "Down", "Up"];
    pub const SPECS: [Spec; COUNT] = [
        pick("keys", "Keys", &KEYS_LABELS, 0, "As played: your chord, fingered as a guitarist would. One finger: a key is a whole chord. In key: the chord that belongs there."),
        pick("quality", "Chord", &QUALITIES, 0, "The chord one finger plays."),
        pick("key", "Key", &NOTES, 9, "The key of the song."),
        pick("scale", "Scale", &SCALES, 1, "The scale of the song."),
        pick("strings", "Strings", &SETS, 1, "Which strings the chord is on."),
        log("strum", "Strum Time", (0.5, 200.0, 12.0), 1, "ms", "Time from the first string to the last."),
        pick("direction", "Direction", &DIRECTIONS, 1, "By beat: down on the beat, up between, like a hand that keeps moving."),
        pct("accent", "Accent", 0.4, "How much the first strings of a stroke are louder than the last."),
    ];
}

/// The right hand.
pub mod hand {
    use super::*;
    offsets!(PLACE, HARD, DIG, MUTE, LENGTH, RELEASE);
    pub const SPECS: [Spec; COUNT] = [
        pct("place", "Place", 0.4, "Where the string is struck: over the neck is round, by the bridge is thin and tight."),
        pct("hard", "Attack", 0.3, "What strikes it: soft flesh, fingertip, nail, pick."),
        pct("dig", "Dig", 0.35, "How hard it is pulled. Far enough, and it slaps back against the fingerboard."),
        pct("mute", "Mute", 0.0, "The palm (or a piece of foam) on the strings by the bridge."),
        log("length", "Chop Length", (15.0, 1500.0, 90.0), 0, "ms", "How long short styles ring before the fingers come off."),
        log("release", "Release", (10.0, 2000.0, 90.0), 0, "ms", "How fast a note dies when the key is let go."),
    ];
}

pub mod strings {
    use super::*;
    offsets!(KIND, BRIGHT, SUSTAIN, ACTION, SYMPATHY, DRIFT, FRETLESS);
    pub const SPECS: [Spec; COUNT] = [
        pick("kind", "Strings", &["Steel"], 0, "What the strings are made of."),
        pct("bright", "Brightness", 0.5, "Dead old strings, or new ones."),
        pct("sustain", "Sustain", 0.5, "How long they ring."),
        pct("action", "Growl", 0.35, "How close the strings are to the fingerboard: buzz, growl and slap."),
        pct("sympathy", "Sympathy", 0.3, "How much the other strings ring along."),
        pct("drift", "Drift", 0.1, "Tuners that do not quite hold."),
        on("fretless", "Fretless", false, "Takes the frets out."),
    ];
}

/// The double bass itself, and what listens to it.
pub mod body {
    use super::*;
    offsets!(BLEND, SIZE, WOOD, AIR, DISTANCE, NEAR);
    pub const SPECS: [Spec; COUNT] = [
        pct("blend", "Mic / Pickup", 0.25, "The microphone in front of it, or the pickup under its bridge."),
        pct("size", "Size", 0.5, "From a small, tight bass to a huge one."),
        pct("wood", "Wood", 0.5, "How long the box rings: dry plywood to old spruce."),
        pct("air", "Air", 0.5, "The deep breath out of the f-holes."),
        pct("distance", "Distance", 0.25, "How far away the microphone is."),
        pct("near", "Proximity", 0.0, "The weight a microphone gives to what is right in front of it."),
    ];
}

pub mod pickup {
    use super::*;
    offsets!(SELECT, TONE, HEIGHT, HUM, CABLE);
    pub const SPECS: [Spec; COUNT] = [
        pick("select", "Pickup", &["Neck", "Middle", "Bridge"], 0, "Which pickup listens."),
        pct("tone", "Tone", 0.7, "The tone knob on the instrument."),
        pct("height", "Height", 0.4, "Close to the strings it is louder and bites."),
        pct("hum", "Hum", 0.05, "Single coils, old cables and a tired amp."),
        pct("cable", "Cable", 0.0, "An old, long one swallows the top, a short new one lets the pickup ring."),
    ];
}

/// The foot on the wah pedals of the rig. Where it rests is a knob of the pedal.
pub mod foot {
    use super::*;
    offsets!(MOTION, DEPTH, RATE, SPEED);
    pub const MOTIONS: [&str; 5] = ["Pedal", "Touch", "Beat", "Strokes", "Groove"];
    pub const SPECS: [Spec; COUNT] = [
        pick("motion", "Foot", &MOTIONS, 3, "What moves the wah. Pedal: you. Touch: how hard you play. Beat: in time. Strokes: down closes, up opens. Groove: what is drawn in the groove."),
        pct("depth", "Way", 0.7, "How far the foot moves, from where the pedal rests."),
        pick("rate", "Rate", &RATE_LABELS, RATE_1_8, "Length of one rock of the pedal, for Beat."),
        log("speed", "Speed", (5.0, 400.0, 60.0), 0, "ms", "How lazily the foot follows."),
    ];
}

/// What is said to the rig as a whole. Its boxes come after everything else.
pub mod rig {
    use super::*;
    offsets!(THROW);
    pub const SPECS: [Spec; COUNT] =
        [on("throw", "Throw", false, "While on, everything goes into the echoes. Flick it on the last hit of a bar.")];
}

/// The desk of the effect, which nobody plays with keys: what goes in, four pads and two hands.
pub mod desk {
    use super::*;
    offsets!(INPUT, DROP, HOLD, KICK, HAND1, HAND2);
    pub const SPECS: [Spec; COUNT] = [
        lin("input", "Input", (-24.0, 12.0, 0.0), "dB", "How hot the sound goes in: tape, desk and valves are driven by it."),
        on("drop", "Drop", false, "While on, the dry sound is gone. Echoes and springs ring on, and what is thrown still echoes."),
        on("hold", "Hold", false, "While on, the echoes go round without fading and take in nothing new."),
        on("kick", "Kick", false, "Each time it goes on: a boot against every spring tank."),
        pct("hand1", "Hand 1", 0.0, "Moves what this sound put into the first hand: a knob or a cable of the rig."),
        pct("hand2", "Hand 2", 0.0, "Moves what this sound put into the second hand."),
    ];
}

/// One place of the rig. What the knobs do is up to the device that stands there, so here they are 0..=1:
/// see `rig::names`.
pub mod place {
    use super::*;
    const HINT: &str = "A knob of whatever stands at this place of the rig.";
    offsets!(ON, K1, K2, K3, K4, K5, K6, K7, K8);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", true, "Turns the box on. Off: the sound goes past it; an echo rings out."),
        pct("k1", "Knob 1", 0.0, HINT),
        pct("k2", "Knob 2", 0.0, HINT),
        pct("k3", "Knob 3", 0.0, HINT),
        pct("k4", "Knob 4", 0.0, HINT),
        pct("k5", "Knob 5", 0.0, HINT),
        pct("k6", "Knob 6", 0.0, HINT),
        pct("k7", "Knob 7", 0.0, HINT),
        pct("k8", "Knob 8", 0.0, HINT),
    ];
}

/// The player's patterns. What they play is in the patch.
pub mod groove {
    use super::*;
    offsets!(ON, SLOT, SYNC, SPEED, SWING, FEEL, GHOSTS, VARY, SEED);
    pub const SLOTS: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "H"];
    pub const SYNCS: [&str; 2] = ["Song", "Key"];
    pub const SPEEDS: [&str; 3] = ["1/2x", "1x", "2x"];
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Hold a key or a chord and the player plays the pattern."),
        pick("slot", "Pattern", &SLOTS, 0, "Which of the eight patterns."),
        pick("sync", "Start", &SYNCS, 0, "Song: locked to the song position. Key: starts when you play."),
        pick("speed", "Speed", &SPEEDS, 1, "Half time, as written, double time."),
        pct("swing", "Swing", 0.0, "Delays every other step: 100 % is a full triplet shuffle."),
        lin("feel", "Feel", (-40.0, 40.0, 0.0), "ms", "Ahead of the beat, or lying back behind it."),
        pct("ghosts", "Ghosts", 0.3, "Loudness of ghost notes and scratches."),
        pct("vary", "Vary", 0.15, "How often the player adds a ghost, skips one or changes a note."),
        steps("seed", "Seed", 1.0, 99.0, 1.0, "Another take. The same seed plays the same thing every time."),
    ];
}

pub mod master {
    use super::*;
    offsets!(VOLUME, WEIGHT, WIDTH, CLIP);
    pub const SPECS: [Spec; COUNT] = [
        Spec { key: "volume", name: "Volume", min: -60.0, max: 12.0, default: -6.0, shape: Shape::Linear { decimals: 1, unit: "dB" }, hint: "Loudness. All the way down is silence." },
        pct("weight", "Weight", 0.0, "Fills in the bottom octave under each note, for big systems."),
        pct("width", "Width", 0.5, "0 % mono, 50 % as it is, 100 % extra wide. The lows stay in the middle."),
        pct("clip", "Clip", 0.1, "Drives the output into a soft ceiling. At 0 % a safety limiter still holds 0 dB."),
    ];
}

/// A run of parameters that belong together.
#[derive(Debug)]
pub struct Block {
    /// Key prefix ("wah").
    pub key: &'static str,
    pub name: &'static str,
    pub specs: &'static [Spec],
    /// Index of the first parameter.
    pub first: usize,
    /// Host id of the first parameter.
    pub id: u32,
}

impl Block {
    /// Ids set aside for each block.
    pub const IDS: u32 = 100;
    pub const fn len(&self) -> usize {
        self.specs.len()
    }
    pub const fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }
    /// Index in the table of the parameter at `offset`.
    pub const fn at(&self, offset: usize) -> usize {
        self.first + offset
    }
}

macro_rules! blocks {
    (@ $first:expr;) => {
        /// Number of parameters in the shared table.
        pub const PARAMS: usize = $first;
    };
    (@ $first:expr; $konst:ident $module:ident $name:literal $id:literal; $($rest:tt)*) => {
        pub static $konst: Block = Block { key: stringify!($module), name: $name, specs: &$module::SPECS, first: $first, id: $id };
        blocks!(@ $first + $module::COUNT; $($rest)*);
    };
    (@ $first:expr; $konst:ident $module:ident $name:literal $id:literal $key:literal; $($rest:tt)*) => {
        pub static $konst: Block = Block { key: $key, name: $name, specs: &$module::SPECS, first: $first, id: $id };
        blocks!(@ $first + $module::COUNT; $($rest)*);
    };
    ($($konst:ident $module:ident $name:literal $id:literal $($key:literal)?;)+) => {
        blocks!(@ 0; $($konst $module $name $id $($key)?;)+);
        /// Every block, in table order.
        pub static BLOCKS: [&Block; [$($id),+].len()] = [$(&$konst),+];
    };
}

blocks! {
    PLAY play "Play" 1000;
    BASS bass "Bass" 1100;
    CHORD chord "Chord" 1200;
    HAND hand "Hand" 1300;
    STRINGS strings "Strings" 1400;
    BODY body "Body" 1500;
    PICKUP pickup "Pickup" 1600;
    FOOT foot "Foot" 1700;
    GROOVE groove "Groove" 1800;
    MASTER master "Master" 1900;
    RIG rig "Rig" 2000;
    DESK desk "Desk" 3300;
    BOX1 place "Box 1" 2100 "box1";
    BOX2 place "Box 2" 2200 "box2";
    BOX3 place "Box 3" 2300 "box3";
    BOX4 place "Box 4" 2400 "box4";
    BOX5 place "Box 5" 2500 "box5";
    BOX6 place "Box 6" 2600 "box6";
    BOX7 place "Box 7" 2700 "box7";
    BOX8 place "Box 8" 2800 "box8";
    BOX9 place "Box 9" 2900 "box9";
    BOX10 place "Box 10" 3000 "box10";
    BOX11 place "Box 11" 3100 "box11";
    BOX12 place "Box 12" 3200 "box12";
}

/// Index of the switch (0) or a knob (1..) of a place of the rig, 0..12.
pub const fn box_at(place: usize, offset: usize) -> usize {
    PARAMS - (BOXES - place) * place::COUNT + offset
}

/// Which place of the rig a parameter belongs to, and which of its knobs it is; 0 is the switch.
pub const fn boxed(index: usize) -> Option<(usize, usize)> {
    const FIRST: usize = box_at(0, 0);
    if index < FIRST || index >= PARAMS {
        return None;
    }
    Some(((index - FIRST) / place::COUNT, (index - FIRST) % place::COUNT))
}

/// Switches and knobs of all places, as the rig wants them.
pub fn knobs(values: &Values) -> Knobs {
    std::array::from_fn(|i| std::array::from_fn(|k| values[box_at(i, k)]))
}

pub fn set_knobs(values: &mut Values, knobs: &Knobs) {
    for (i, v) in knobs.iter().flatten().enumerate() {
        values[box_at(0, 0) + i] = *v;
    }
}

/// One row of an instrument's table.
#[derive(Debug)]
pub struct Param {
    /// Stable host id.
    pub id: u32,
    /// Stable saved-state key: "wah_pedal".
    pub key: String,
    /// Full name for the host: "Wah Pedal".
    pub name: String,
    /// With the instrument's own default and list.
    pub spec: Spec,
    pub block: &'static Block,
    pub offset: usize,
}

/// Plain values of every parameter in the shared table, also those the instrument does not show
/// (they stay at their defaults, which must leave the sound alone).
pub type Values = [f32; PARAMS];

/// Whether `kind` has a use for parameter `offset` of `block`.
fn has(kind: Kind, block: &Block, offset: usize) -> bool {
    use Kind::*;
    if kind.is_effect() {
        return match block.key {
            "master" => matches!(offset, master::VOLUME | master::WIDTH),
            key => key == "rig" || key == "desk" || key.starts_with("box"),
        };
    }
    let guitar = kind.is_guitar();
    match block.key {
        "play" if matches!(offset, play::HAND | play::PICK) => kind == Roots,
        "bass" => !guitar,
        "chord" => guitar,
        "body" => kind == Upright,
        "pickup" => kind != Upright,
        "desk" => false,
        "strings" if offset == strings::FRETLESS => kind == Roots,
        // On guitars it would only be mud.
        "master" if offset == master::WEIGHT => !guitar,
        _ => true,
    }
}

/// The lists an instrument fills in itself.
fn labels(kind: Kind, block: &Block, offset: usize) -> Option<&'static [&'static str]> {
    match (block.key, offset) {
        ("play", play::STYLE) => Some(kind.style_names()),
        ("strings", strings::KIND) => Some(kind.string_names()),
        ("pickup", pickup::SELECT) => Some(kind.pickup_names()),
        _ => None,
    }
}

/// Where an instrument starts, when it is not where the table says: first what all its takes have in common,
/// then what is different in this one.
fn starts(kind: Kind, take: usize) -> Vec<(&'static str, f32)> {
    type List = &'static [(&'static str, f32)];
    let (all, takes): (List, &[List]) = match kind {
        Kind::Upright => (
            &[
                ("hand_dig", 0.45), ("hand_release", 110.0), ("strings_sustain", 0.3), ("bass_chord", 3.0), ("master_width", 0.45),
            ],
            &[
                // Deep: the flesh of the finger, a big box, a microphone close enough to catch its breath.
                &[
                    ("hand_place", 0.42), ("hand_hard", 0.28), ("strings_bright", 0.4), ("strings_action", 0.44), ("play_noise", 0.5),
                    ("body_size", 0.46), ("body_air", 0.6), ("body_wood", 0.6), ("body_distance", 0.05), ("body_near", 0.75),
                    ("body_blend", 0.42), ("strings_sustain", 0.6), ("master_volume", -8.0),
                ],
                // Pickup: a third of it is the force under the bridge.
                &[
                    ("hand_place", 0.45), ("hand_hard", 0.42), ("strings_action", 0.42), ("play_noise", 0.27), ("body_blend", 0.33),
                    ("master_clip", 0.6), ("master_volume", -7.0),
                ],
                // Open mic: wood and fingers between 250 Hz and 3 kHz are what makes one real. A little more of the
                // growl, and every note slaps; a little less, and none does.
                &[
                    ("hand_place", 0.4), ("hand_hard", 0.4), ("strings_bright", 0.48), ("strings_action", 0.46), ("play_noise", 0.55),
                    ("body_air", 0.42), ("body_blend", 0.6), ("master_volume", -2.0),
                ],
            ],
        ),
        Kind::Offbeat => (
            &[
                ("play_legato", 0.0), ("play_neck", 5.0), ("play_wheel", 3.0), ("chord_strum", 9.0), ("hand_length", 85.0),
                ("strings_action", 0.2), ("strings_sympathy", 0.0), ("pickup_select", 2.0),
            ],
            &[
                &[
                    ("hand_place", 0.62), ("hand_hard", 0.7), ("strings_bright", 0.85), ("play_noise", 0.25), ("pickup_tone", 0.85),
                    ("pickup_cable", 0.75), ("master_volume", -4.1),
                ],
                &[
                    ("hand_place", 0.58), ("hand_hard", 0.62), ("strings_bright", 0.42), ("pickup_tone", 0.87),
                    ("pickup_cable", 0.4), ("master_volume", -1.7),
                ],
            ],
        ),
        Kind::Wacka => (
            &[
                ("foot_motion", 1.0), ("foot_depth", 0.6), ("play_legato", 1.0), ("play_neck", 7.0), ("play_wheel", 2.0),
                ("play_press", 2.0), ("chord_quality", 5.0), ("chord_strum", 8.0), ("hand_length", 110.0), ("strings_action", 0.25),
                ("strings_sympathy", 0.0), ("pickup_select", 1.0),
            ],
            &[
                &[
                    ("hand_place", 0.55), ("hand_hard", 0.68), ("strings_bright", 0.85), ("play_noise", 0.25), ("pickup_tone", 1.0),
                    ("pickup_cable", 0.75), ("master_volume", -3.6),
                ],
                &[
                    ("hand_place", 0.5), ("hand_hard", 0.6), ("strings_bright", 0.38), ("pickup_tone", 0.95),
                    ("pickup_cable", 0.4), ("master_volume", -1.6),
                ],
            ],
        ),
        Kind::Roots => (
            &[
                ("pickup_select", 0.0), ("hand_dig", 0.4), ("hand_mute", 0.05), ("strings_action", 0.15), ("strings_sympathy", 0.0),
                ("master_width", 0.3),
            ],
            &[
                // Round: the side of the thumb near the neck and the tone knob half closed, on strings that were
                // never changed. They ring for long: what holds the note is the wood and a slow squeeze.
                &[
                    ("hand_place", 0.3), ("hand_hard", 0.22), ("strings_bright", 0.42), ("strings_sustain", 0.75), ("pickup_tone", 0.5),
                    ("master_volume", -4.2),
                ],
                // Wood: deep, but with something in it: the finger away from the neck, flat strings that are not quite dead.
                &[
                    ("hand_place", 0.45), ("hand_hard", 0.6), ("strings_bright", 0.35), ("strings_sustain", 0.3), ("pickup_tone", 0.65),
                    ("master_weight", 0.35), ("master_volume", -1.7),
                ],
            ],
        ),
        Kind::Dubwise => (&[("master_volume", 0.0)], &[]),
    };
    [all, takes.get(take).copied().unwrap_or_default()].concat()
}

/// Where everything stands in a new sound in one of the takes. In the first it is as [`defaults`] says.
pub fn starting(kind: Kind, take: usize) -> Values {
    let mut values: Values = std::array::from_fn(|i| table(kind)[i].block.specs[table(kind)[i].offset].default);
    for (key, v) in starts(kind, take) {
        if let Some(i) = index_of(key) {
            values[i] = v;
        }
    }
    set_knobs(&mut values, &crate::rig::words::start(kind, take).knobs);
    values
}

fn build(kind: Kind) -> Vec<Param> {
    let (rig, starts) = (crate::rig::words::start(kind, 0).knobs, starts(kind, 0));
    let mut out = Vec::with_capacity(PARAMS);
    for block in BLOCKS {
        for (offset, spec) in block.specs.iter().enumerate() {
            let mut spec = *spec;
            if let Some(labels) = labels(kind, block, offset) {
                spec.shape = Shape::Choice(labels);
                spec.max = (labels.len() - 1) as f32;
            }
            let key = if block.key == "rig" { spec.key.to_owned() } else { format!("{}_{}", block.key, spec.key) };
            if let Some((_, start)) = starts.iter().rfind(|(k, _)| *k == key) {
                spec.default = *start;
            }
            if let Some((place, knob)) = boxed(out.len()) {
                spec.default = rig[place][knob];
            }
            // "Foot" of the block "Foot" is not "Foot Foot".
            let name = if spec.name.starts_with(block.name) || matches!(block.key, "play" | "hand" | "master" | "rig" | "desk") {
                spec.name.to_owned()
            } else {
                format!("{} {}", block.name, spec.name)
            };
            out.push(Param { id: block.id + offset as u32, key, name, spec, block, offset });
        }
    }
    out
}

static TABLES: LazyLock<[Vec<Param>; Kind::ALL.len()]> = LazyLock::new(|| Kind::ALL.map(build));
static EXPOSED: LazyLock<[Vec<usize>; Kind::ALL.len()]> = LazyLock::new(|| {
    Kind::ALL.map(|kind| (0..PARAMS).filter(|&i| has(kind, table(kind)[i].block, table(kind)[i].offset)).collect())
});

/// The whole table as `kind` has it, [`PARAMS`] rows. Built on first use: call it once off the
/// audio thread before audio starts.
pub fn table(kind: Kind) -> &'static [Param] {
    &TABLES[kind as usize]
}

/// Indices into the table of what `kind` shows to the host and the player, in order.
pub fn exposed(kind: Kind) -> &'static [usize] {
    &EXPOSED[kind as usize]
}

pub fn index_of(key: &str) -> Option<usize> {
    table(Kind::Upright).iter().position(|p| p.key == key)
}

pub fn defaults(kind: Kind) -> Values {
    std::array::from_fn(|i| table(kind)[i].spec.default)
}

const _: () = assert!(RATE_1_4 < RATE_1_16);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_table_is_consistent() {
        for kind in Kind::ALL {
            let t = table(kind);
            assert_eq!(t.len(), PARAMS);
            assert_eq!(t.iter().map(|p| p.id).collect::<HashSet<_>>().len(), PARAMS, "ids are unique");
            assert_eq!(t.iter().map(|p| &p.key).collect::<HashSet<_>>().len(), PARAMS, "keys are unique");
            assert_eq!(t.iter().map(|p| &p.name).collect::<HashSet<_>>().len(), PARAMS, "names are unique");
            for (i, p) in t.iter().enumerate() {
                let s = &p.spec;
                assert!(s.min <= s.max && s.sanitize(s.default) == s.default, "{kind:?} {}", p.key);
                assert!(!matches!(s.shape, Shape::Log { .. }) || s.min > 0.0, "{}", p.key);
                assert_eq!((index_of(&p.key), p.block.at(p.offset)), (Some(i), i));
            }
            for (key, v) in (0..kind.takes().len()).flat_map(|take| starts(kind, take)) {
                let i = index_of(key).unwrap_or_else(|| panic!("{kind:?} starts a parameter that is not there: {key}"));
                assert!(exposed(kind).contains(&i), "{kind:?} changes {key} but does not show it");
                assert_eq!(t[i].spec.sanitize(v), v, "{kind:?} {key}");
            }
            assert_eq!(starting(kind, 0), defaults(kind));
        }
        for (i, a) in BLOCKS.iter().enumerate() {
            assert!(a.len() < Block::IDS as usize && a.id % Block::IDS == 0, "{}", a.key);
            assert!(BLOCKS[..i].iter().all(|b| b.id != a.id), "{} has ids of its own", a.key);
        }
    }

    #[test]
    fn places_of_the_rig_are_found_by_index() {
        for (i, block) in [&BOX1, &BOX2, &BOX3, &BOX4, &BOX5, &BOX6, &BOX7, &BOX8, &BOX9, &BOX10, &BOX11, &BOX12].iter().enumerate() {
            for knob in 0..place::COUNT {
                assert_eq!((block.at(knob), boxed(block.at(knob))), (box_at(i, knob), Some((i, knob))));
            }
        }
        assert_eq!((boxed(RIG.at(rig::THROW)), boxed(PARAMS)), (None, None));
        let mut values = defaults(Kind::Roots);
        let mut all = knobs(&values);
        all[11][8] = 0.25;
        set_knobs(&mut values, &all);
        assert_eq!((values[PARAMS - 1], knobs(&values)), (0.25, all));
    }

    #[test]
    fn instruments_show_what_they_have() {
        let shows = |kind, key: &str| exposed(kind).contains(&index_of(key).unwrap());
        assert!(shows(Kind::Upright, "body_air") && !shows(Kind::Roots, "body_air"));
        assert!(shows(Kind::Wacka, "box12_k8") && shows(Kind::Upright, "throw"), "any instrument can have any rig");
        assert!(shows(Kind::Offbeat, "chord_strum") && !shows(Kind::Roots, "chord_strum"));
        assert!(shows(Kind::Roots, "strings_fretless") && !shows(Kind::Wacka, "strings_fretless"));
        assert!(Kind::INSTRUMENTS.iter().all(|k| !shows(*k, "desk_drop")), "the desk is the effect's");
    }

    #[test]
    fn the_effect_shows_its_desk_the_boxes_and_the_way_out() {
        let kind = Kind::Dubwise;
        let keys: Vec<&str> = exposed(kind).iter().map(|i| table(kind)[*i].key.as_str()).filter(|k| !k.starts_with("box")).collect();
        let desk = ["desk_input", "desk_drop", "desk_hold", "desk_kick", "desk_hand1", "desk_hand2"];
        assert_eq!(keys, [&["master_volume", "master_width", "throw"], &desk[..]].concat());
        assert_eq!(exposed(kind).len(), keys.len() + BOXES * place::COUNT);
        assert_eq!((table(kind)[MASTER.at(master::VOLUME)].spec.default, DESK.at(desk::DROP) < box_at(0, 0)), (0.0, true));
        assert_eq!(table(kind)[DESK.at(desk::HAND2)].id, 3305);
    }
}
