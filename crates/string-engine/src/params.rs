//! Every parameter of the four instruments, as one flat table.
//!
//! All four share one table, so the engine has one index for each thing; an instrument only shows
//! the parameters that mean something on it ([`exposed`]), with its own defaults and lists
//! ([`table`]). A parameter's index is `BLOCK.at(offset)`, for example `WAH.at(wah::PEDAL)`.
//! Indices may change between versions; ids and keys may not. New parameters go at the END of
//! their block (each block has [`Block::IDS`] ids to grow into); lists only grow at their end.

use crate::kind::Kind;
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
    offsets!(STYLE, LATCH, TOUCH, VELOCITY, LEGATO, SLIDE, VIBRATO, VIB_RATE, WHEEL, PRESS, BEND, HUMAN, NOISE, NECK, TUNE, RIGHT_KEYS);
    pub const LEGATOS: [&str; 4] = ["Off", "Hammer", "Slide", "By interval"];
    /// What the mod wheel and key pressure do.
    pub const TARGETS: [&str; 8] = ["Nothing", "Vibrato", "Wah", "Mute", "Tone", "Dig", "Echo", "Tremolo"];
    pub const RIGHT: [&str; 3] = ["Off", "Strokes", "Patterns"];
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
    offsets!(BLEND, SIZE, WOOD, AIR, DISTANCE);
    pub const SPECS: [Spec; COUNT] = [
        pct("blend", "Mic / Pickup", 0.25, "The microphone in front of it, or the pickup under its bridge."),
        pct("size", "Size", 0.5, "From a small, tight bass to a huge one."),
        pct("wood", "Wood", 0.5, "How long the box rings: dry plywood to old spruce."),
        pct("air", "Air", 0.5, "The deep breath out of the f-holes."),
        pct("distance", "Distance", 0.25, "How far away the microphone is."),
    ];
}

pub mod pickup {
    use super::*;
    offsets!(SELECT, TONE, HEIGHT, HUM);
    pub const SPECS: [Spec; COUNT] = [
        pick("select", "Pickup", &["Neck", "Middle", "Bridge"], 0, "Which pickup listens."),
        pct("tone", "Tone", 0.7, "The tone knob on the instrument."),
        pct("height", "Height", 0.4, "Close to the strings it is louder and bites."),
        pct("hum", "Hum", 0.05, "Single coils, old cables and a tired amp."),
    ];
}

pub mod comp {
    use super::*;
    offsets!(ON, AMOUNT, SPEED, LEVEL);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        pct("amount", "Squeeze", 0.4, "How much it evens out."),
        pct("speed", "Speed", 0.5, "Slow lets the attack through; fast clamps it."),
        lin("level", "Level", (-12.0, 12.0, 0.0), "dB", "Loudness after it."),
    ];
}

pub mod wah {
    use super::*;
    offsets!(ON, MODEL, MOTION, PEDAL, HEEL, TOE, RESO, DEPTH, RATE, FOOT, AFTER_FUZZ, MIX);
    pub const MODELS: [&str; 4] = ["Weeper", "Shaft", "Clyde", "Auto Mu"];
    pub const MOTIONS: [&str; 5] = ["Pedal", "Touch", "Beat", "Strokes", "Groove"];
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        pick("model", "Model", &MODELS, 0, "The pedal."),
        pick("motion", "Foot", &MOTIONS, 3, "What moves it. Pedal: you. Touch: how hard you play. Beat: in time. Strokes: down closes, up opens. Groove: what is drawn in the groove."),
        pct("pedal", "Pedal", 0.4, "Where the pedal is; the other motions start from here."),
        log("heel", "Heel", (150.0, 1200.0, 420.0), 0, "Hz", "The low end of its travel."),
        log("toe", "Toe", (800.0, 5000.0, 2200.0), 0, "Hz", "The high end of its travel."),
        pct("reso", "Quack", 0.55, "How sharp the peak is."),
        pct("depth", "Depth", 0.7, "How far the foot moves."),
        pick("rate", "Rate", &RATE_LABELS, RATE_1_8, "Length of one rock of the pedal, for Beat."),
        log("foot", "Foot Speed", (5.0, 400.0, 60.0), 0, "ms", "How lazily the foot follows."),
        on("after_fuzz", "After Fuzz", false, "Off: wah into fuzz, a voice. On: fuzz into wah, a siren."),
        pct("mix", "Mix", 1.0, "Pedal against bypass."),
    ];
}

pub mod fuzz {
    use super::*;
    offsets!(ON, GAIN, TONE, STARVE, LEVEL);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        pct("gain", "Fuzz", 0.6, "How much."),
        pct("tone", "Tone", 0.5, "Dark and woolly to thin and buzzing."),
        pct("starve", "Starve", 0.0, "A dying battery: it splutters and gates."),
        lin("level", "Level", (-24.0, 12.0, 0.0), "dB", "Loudness after it."),
    ];
}

pub mod phaser {
    use super::*;
    offsets!(ON, RATE, DEPTH, FEEDBACK, MIX);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        log("rate", "Rate", (0.03, 8.0, 0.4), 2, "Hz", "Speed of the sweep."),
        pct("depth", "Depth", 0.7, "How far it sweeps."),
        pct("feedback", "Feedback", 0.2, "How sharp the notches are."),
        pct("mix", "Mix", 0.5, "Phased against dry."),
    ];
}

pub mod amp {
    use super::*;
    offsets!(ON, MODEL, DRIVE, BASS, MID, TREBLE, SAG, CAB, MIC, DIRECT, LEVEL);
    pub const MODELS: [&str; 5] = ["Black panel", "Tweed", "British", "Flip-top", "Solid state"];
    pub const CABS: [&str; 8] = ["Off", "1x12 open", "2x12 open", "4x10 open", "4x12 closed", "1x15 bass", "8x10 bass", "2x18 scoop"];
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", true, "Turns the amp on. The cabinet stays."),
        pick("model", "Amp", &MODELS, 0, "The amp."),
        pct("drive", "Drive", 0.3, "Clean, warm, breaking up, cooked."),
        pct("bass", "Bass", 0.5, "Tone control."),
        pct("mid", "Mid", 0.5, "Tone control."),
        pct("treble", "Treble", 0.5, "Tone control."),
        pct("sag", "Sag", 0.3, "How much hard notes make the power supply give way and swell back."),
        pick("cab", "Cabinet", &CABS, 2, "The speakers."),
        pct("mic", "Mic Place", 0.35, "In front of the middle of the cone is bright, its edge is dark."),
        pct("direct", "Direct", 0.0, "Mixes in the instrument straight from the cable."),
        lin("level", "Level", (-24.0, 24.0, 0.0), "dB", "Loudness after it."),
    ];
}

pub mod trem {
    use super::*;
    offsets!(ON, SYNC, RATE, HZ, DEPTH, SHAPE);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        on("sync", "Sync", false, "Rate in note lengths or in Hz."),
        pick("rate", "Rate", &RATE_LABELS, RATE_1_8, "Length of one pulse."),
        log("hz", "Speed", (0.5, 16.0, 5.5), 1, "Hz", "Pulses per second when not synced."),
        pct("depth", "Depth", 0.5, "How deep it goes."),
        pct("shape", "Shape", 0.0, "Smooth to chopped."),
    ];
}

/// The tape echo of the dub desk.
pub mod echo {
    use super::*;
    offsets!(ON, SYNC, TIME, MS, FEEDBACK, TONE, WEAR, SEND, THROW, DUCK, WIDTH);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        on("sync", "Sync", true, "Time in note lengths or in milliseconds."),
        pick("time", "Time", &RATE_LABELS, 10, "Length of an echo."),
        log("ms", "Tape Time", (20.0, 2000.0, 380.0), 0, "ms", "Length of an echo when not synced. Turn it while it sounds: the tape bends."),
        pct("feedback", "Feedback", 0.45, "How many echoes. Past 90 % it feeds itself and builds up."),
        pct("tone", "Tone", 0.4, "Each echo gets darker, or thinner."),
        pct("wear", "Wear", 0.35, "Wow, flutter and a tired tape."),
        pct("send", "Send", 0.3, "How much goes into the echo."),
        on("throw", "Throw", false, "While on, everything goes into the echo. Flick it on the last hit of a bar."),
        pct("duck", "Duck", 0.2, "Echoes step back while you play."),
        pct("width", "Width", 0.4, "Echoes in the middle, or from side to side."),
    ];
}

pub mod spring {
    use super::*;
    offsets!(ON, DECAY, DRIP, TONE, MIX);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        log("decay", "Decay", (0.3, 8.0, 2.2), 1, "s", "Time to die away."),
        pct("drip", "Drip", 0.5, "Tight little splashes to long wet boings."),
        pct("tone", "Tone", 0.5, "Dark to bright."),
        pct("mix", "Mix", 0.25, "Loudness of the springs."),
    ];
}

/// The filters of the dub desk, after everything but the room.
pub mod dub {
    use super::*;
    offsets!(HIGHPASS, LOWPASS, SENDS_ONLY);
    /// The steps of the big knob. Off first.
    pub const HIGHPASS_LABELS: [&str; 11] = ["Off", "70 Hz", "100 Hz", "150 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "3 kHz", "5 kHz", "7.5 kHz"];
    pub const HIGHPASS_HZ: [f32; 11] = [0.0, 70.0, 100.0, 150.0, 250.0, 500.0, 1000.0, 2000.0, 3000.0, 5000.0, 7500.0];
    pub const SPECS: [Spec; COUNT] = [
        pick("highpass", "Big Knob", &HIGHPASS_LABELS, 0, "The stepped high-pass filter of a dub desk. Click it round in time."),
        log("lowpass", "Low Pass", (60.0, 20000.0, 20000.0), 0, "Hz", "Takes the top off."),
        on("sends_only", "Echoes Only", false, "The filters only touch the echo and the springs."),
    ];
}

pub mod room {
    use super::*;
    offsets!(MIX, SIZE);
    pub const SPECS: [Spec; COUNT] = [
        pct("mix", "Room", 0.12, "How much of the room you hear."),
        pct("size", "Room Size", 0.35, "A dead booth, a studio, a club, a hall."),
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
    ($($konst:ident $module:ident $name:literal $id:literal;)+) => {
        blocks!(@ 0; $($konst $module $name $id;)+);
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
    COMP comp "Compressor" 1700;
    WAH wah "Wah" 1800;
    FUZZ fuzz "Fuzz" 1900;
    PHASER phaser "Phaser" 2000;
    AMP amp "Amp" 2100;
    TREM trem "Tremolo" 2200;
    ECHO echo "Echo" 2300;
    SPRING spring "Spring" 2400;
    DUB dub "Desk" 2500;
    ROOM room "Room" 2600;
    GROOVE groove "Groove" 2700;
    MASTER master "Master" 2800;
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
    let guitar = kind.is_guitar();
    match block.key {
        "bass" => !guitar,
        "chord" => guitar,
        "body" => kind == Upright,
        "pickup" => kind != Upright,
        "wah" | "fuzz" => matches!(kind, Wacka | Roots),
        "phaser" | "trem" | "spring" => kind != Upright,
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

/// Where an instrument starts, when it is not where the table says.
fn starts(kind: Kind) -> &'static [(&'static str, f32)] {
    match kind {
        Kind::Upright => &[
            ("hand_place", 0.45), ("hand_hard", 0.42), ("hand_dig", 0.45), ("hand_release", 110.0),
            ("strings_action", 0.55), ("strings_sustain", 0.3), ("play_noise", 0.45), ("bass_chord", 3.0),
            ("body_blend", 0.35), ("amp_on", 0.0), ("amp_cab", 0.0), ("room_mix", 0.18), ("master_width", 0.45),
        ],
        Kind::Offbeat => &[
            ("play_legato", 0.0), ("play_neck", 5.0), ("play_wheel", 6.0), ("chord_strum", 9.0),
            ("hand_place", 0.62), ("hand_hard", 0.8), ("hand_length", 85.0), ("strings_action", 0.2),
            ("strings_sympathy", 0.0), ("pickup_select", 2.0), ("pickup_tone", 0.85), ("spring_on", 1.0),
            ("spring_mix", 0.18), ("spring_decay", 1.8), ("amp_bass", 0.25), ("amp_treble", 0.7), ("amp_drive", 0.22),
            ("amp_mic", 0.25),
        ],
        Kind::Wacka => &[
            ("play_legato", 1.0), ("play_neck", 7.0), ("play_wheel", 2.0), ("play_press", 2.0),
            ("chord_quality", 5.0), ("chord_strum", 8.0), ("hand_place", 0.55), ("hand_hard", 0.75),
            ("hand_length", 110.0), ("strings_action", 0.25), ("strings_sympathy", 0.0), ("strings_bright", 0.65),
            ("pickup_tone", 1.0), ("pickup_select", 1.0), ("wah_on", 1.0), ("wah_motion", 1.0), ("wah_pedal", 0.5),
            ("wah_depth", 0.6), ("wah_heel", 450.0), ("wah_toe", 2600.0), ("comp_on", 1.0), ("amp_drive", 0.3),
            ("amp_treble", 0.6), ("amp_mic", 0.25),
        ],
        Kind::Roots => &[
            ("hand_place", 0.2), ("hand_hard", 0.2), ("hand_dig", 0.4), ("hand_mute", 0.15), ("strings_bright", 0.4),
            ("strings_sustain", 0.3), ("strings_action", 0.15), ("strings_sympathy", 0.0), ("pickup_tone", 0.35),
            ("amp_model", 3.0), ("amp_cab", 5.0), ("amp_direct", 0.35), ("comp_on", 1.0), ("comp_amount", 0.2),
            ("comp_speed", 0.25), ("room_mix", 0.0), ("echo_tone", 0.35), ("master_volume", -7.5), ("master_weight", 0.35),
            ("master_width", 0.3),
        ],
    }
}

fn build(kind: Kind) -> Vec<Param> {
    let mut out = Vec::with_capacity(PARAMS);
    for block in BLOCKS {
        for (offset, spec) in block.specs.iter().enumerate() {
            let mut spec = *spec;
            if let Some(labels) = labels(kind, block, offset) {
                spec.shape = Shape::Choice(labels);
                spec.max = (labels.len() - 1) as f32;
            }
            let key = format!("{}_{}", block.key, spec.key);
            if let Some((_, start)) = starts(kind).iter().find(|(k, _)| *k == key) {
                spec.default = *start;
            }
            // "Room" of the block "Room" is not "Room Room".
            let name = if spec.name.starts_with(block.name) || matches!(block.key, "play" | "hand" | "master") {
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
            for (key, _) in starts(kind) {
                let i = index_of(key).unwrap_or_else(|| panic!("{kind:?} starts a parameter that is not there: {key}"));
                assert!(exposed(kind).contains(&i), "{kind:?} changes {key} but does not show it");
            }
        }
        for pair in BLOCKS.windows(2) {
            assert!(pair[0].id + Block::IDS <= pair[1].id && pair[0].len() < Block::IDS as usize, "{}", pair[1].key);
        }
    }

    #[test]
    fn instruments_show_what_they_have() {
        let shows = |kind, key: &str| exposed(kind).contains(&index_of(key).unwrap());
        assert!(shows(Kind::Upright, "body_air") && !shows(Kind::Roots, "body_air"));
        assert!(shows(Kind::Wacka, "wah_pedal") && !shows(Kind::Upright, "wah_pedal"));
        assert!(shows(Kind::Offbeat, "chord_strum") && !shows(Kind::Roots, "chord_strum"));
        assert!(shows(Kind::Roots, "strings_fretless") && !shows(Kind::Wacka, "strings_fretless"));
    }
}
