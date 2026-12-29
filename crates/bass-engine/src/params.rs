//! Every parameter of the synth, as one flat table.
//!
//! The table is made of blocks (an oscillator, a filter, an effect...), some repeated. A
//! parameter's index is `BLOCK.at(copy, offset)`, for example `OSC.at(0, osc::POS)`. Indices may
//! change between versions; ids and keys may not. New parameters go at the END of their block (each copy has [`Block::ids`] ids to grow into).
//!
//! Modulation works in normalized space (0..=1 control positions): what a parameter plays is
//! `from_normalized(clamp(to_normalized(value) + sum of amount * source))`.

use dsp_kit::spec::{Shape, Spec};
use std::sync::LazyLock;

pub use dsp_kit::rates::{RATE_1_16, RATE_1_4, RATE_1_8, RATE_BEATS, RATE_LABELS};

const fn pct(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: 0.0, max: 1.0, default, shape: Shape::Percent, hint }
}
const fn bi(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    Spec { key, name, min: -1.0, max: 1.0, default, shape: Shape::Percent, hint }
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

/// Where a source is sent. "Clean" goes past filters and effects, straight to the output stage.
pub const ROUTES: [&str; 5] = ["Filter 1", "Filter 2", "Both", "Effects", "Clean"];

pub mod osc {
    use super::*;
    pub const COPIES: usize = 3;
    offsets!(ON, OCTAVE, PITCH, LEVEL, PAN, POS, WARP_MODE, WARP, FM_MODE, FM_SOURCE, FM, UNISON, DETUNE, SPREAD, PHASE, PHASE_RAND, ROUTE);
    /// The one-word job of each: see docs/design/growl.md for what they do to the phase.
    pub const WARPS: [&str; 14] = [
        "Off", "Sync", "Soft sync", "Bend +", "Bend -", "Bend +/-", "PWM", "Asym", "Mirror", "Squeeze", "Fold", "Quantize",
        "Feedback", "Formant",
    ];
    pub const FM_MODES: [&str; 3] = ["Phase", "Ring", "AM"];
    /// Oscillator n can take the ones after it, so there is never a loop: 1 takes 2, 3, sub and
    /// noise; a source that is not after the oscillator means no modulation.
    pub const FM_SOURCES: [&str; 5] = ["Osc 1", "Osc 2", "Osc 3", "Sub", "Noise"];
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns the oscillator on."),
        steps("octave", "Octave", -4.0, 4.0, 0.0, "Octaves up or down."),
        lin("pitch", "Pitch", (-24.0, 24.0, 0.0), "st", "Semitones up or down."),
        pct("level", "Level", 0.7, "Loudness. FM takes the oscillator before this, so 0 % still modulates."),
        bi("pan", "Pan", 0.0, "Left or right."),
        pct("pos", "Position", 0.0, "Where in the wavetable it reads. The heart of a growl: modulate it."),
        pick("warp_mode", "Warp", &WARPS, 0, "How the wave is bent while it is read."),
        pct("warp", "Warp Amount", 0.0, "How far the wave is bent."),
        pick("fm_mode", "FM Mode", &FM_MODES, 0, "Phase: classic FM growl. Ring and AM: metallic."),
        pick("fm_source", "FM Source", &FM_SOURCES, 3, "What modulates this oscillator."),
        pct("fm", "FM Amount", 0.0, "How hard the source modulates it."),
        steps("unison", "Unison", 1.0, 9.0, 1.0, "Copies playing at once."),
        pct("detune", "Detune", 0.2, "How far apart the copies are tuned."),
        pct("spread", "Spread", 0.7, "How wide the copies are in stereo."),
        pct("phase", "Phase", 0.0, "Where in the wave a note starts."),
        pct("phase_rand", "Phase Random", 0.0, "How much the start changes from note to note. 0 %: every hit the same."),
        pick("route", "Route", &ROUTES, 0, "Where it goes."),
    ];
}

pub mod sub {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(ON, SHAPE, OCTAVE, LEVEL, HARMONICS, ROUTE);
    pub const SHAPES: [&str; 4] = ["Sine", "Triangle", "Square", "Saw"];
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", true, "Turns the sub on."),
        pick("shape", "Shape", &SHAPES, 0, "The sub's wave."),
        steps("octave", "Octave", -3.0, 1.0, -1.0, "Octaves up or down."),
        pct("level", "Level", 0.7, "Loudness."),
        pct("harmonics", "Harmonics", 0.0, "Adds warm harmonics so small speakers hear it."),
        pick("route", "Route", &ROUTES, 4, "Clean keeps it solid under any amount of mangling."),
    ];
}

pub mod noise {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(ON, KIND, LEVEL, COLOR, PAN, ROUTE);
    pub const KINDS: [&str; 5] = ["White", "Pink", "Crackle", "Digital", "Metal"];
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns the noise on."),
        pick("kind", "Kind", &KINDS, 0, "What kind of noise."),
        pct("level", "Level", 0.4, "Loudness."),
        bi("color", "Color", 0.0, "Darker or brighter."),
        bi("pan", "Pan", 0.0, "Left or right."),
        pick("route", "Route", &ROUTES, 0, "Where it goes."),
    ];
}

/// Filter kinds, shared by the voice filters and the effect filter.
pub const FILTERS: [&str; 18] = [
    "Ladder 24", "Ladder 12", "Acid", "Clean low 12", "Clean low 24", "Band 12", "Band 24", "High 12", "High 24", "Notch",
    "Peak", "Comb +", "Comb -", "Phaser", "Vowel", "Scream", "Zap", "Notch row",
];

pub mod filter {
    use super::*;
    pub const COPIES: usize = 2;
    offsets!(ON, KIND, CUTOFF, RESO, DRIVE, MORPH, KEY, MIX, LEVEL);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns the filter on; off passes sound through."),
        pick("kind", "Kind", &FILTERS, 0, "What kind of filter."),
        log("cutoff", "Cutoff", (20.0, 20000.0, 800.0), 0, "Hz", "The classic wobble target."),
        pct("reso", "Resonance", 0.2, "Emphasis at the cutoff."),
        pct("drive", "Drive", 0.0, "Pushes the filter into saturation."),
        pct("morph", "Morph", 0.0, "Vowel: A E I O U. Phaser: spacing. Comb: damping. Zap: how many times it smears. Notch row: spacing. Others: fatness, how much low end survives resonance."),
        pct("key", "Key Track", 0.0, "How far the cutoff follows the note, around C2."),
        pct("mix", "Mix", 1.0, "Filtered against unfiltered."),
        lin("level", "Level", (-24.0, 24.0, 0.0), "dB", "Loudness after the filter."),
    ];
}

pub mod env {
    use super::*;
    /// Envelope 1 is also the loudness of the note.
    pub const COPIES: usize = 3;
    offsets!(DELAY, ATTACK, HOLD, DECAY, SUSTAIN, RELEASE, CURVE);
    pub const SPECS: [Spec; COUNT] = [
        log("delay", "Delay", (0.1, 4000.0, 0.1), 1, "ms", "Wait before the attack."),
        log("attack", "Attack", (0.5, 10000.0, 1.0), 1, "ms", "Time to full."),
        log("hold", "Hold", (0.1, 4000.0, 0.1), 1, "ms", "Time at full."),
        log("decay", "Decay", (1.0, 20000.0, 400.0), 1, "ms", "Time down to the sustain."),
        pct("sustain", "Sustain", 1.0, "Level while the key is held."),
        log("release", "Release", (1.0, 20000.0, 60.0), 1, "ms", "Time to silence after the key."),
        bi("curve", "Curve", 0.5, "Shape of the slopes: 0 is straight, right is snappy, left is slow to start."),
    ];
}

pub mod lfo {
    use super::*;
    pub const COPIES: usize = 4;
    offsets!(MODE, SYNC, RATE, HZ, PHASE, SMOOTH, RISE);
    pub const MODES: [&str; 3] = ["Retrig", "Song", "One shot"];
    pub const SPECS: [Spec; COUNT] = [
        pick("mode", "Mode", &MODES, 0, "Retrig: starts with each note. Song: locked to the song position. One shot: once per note."),
        on("sync", "Sync", true, "Rate in note lengths or in Hz."),
        pick("rate", "Rate", &RATE_LABELS, RATE_1_4, "Length of one cycle. Modulating it moves through the list."),
        log("hz", "Speed", (0.02, 200.0, 2.0), 2, "Hz", "Cycles per second when not synced."),
        pct("phase", "Phase", 0.0, "Where in the shape it starts."),
        pct("smooth", "Smooth", 0.0, "Rounds the corners."),
        log("rise", "Rise", (1.0, 8000.0, 1.0), 0, "ms", "Fades in after the note starts."),
    ];
}

/// The wobble lane: a pattern in which every step has its own speed (see `patch::Wobble`).
pub mod wobble {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(MODE, SPEED, SMOOTH, DEPTH, KEYS, SHIFT, LANE);
    pub const MODES: [&str; 2] = ["Retrig", "Song"];
    pub const SPEEDS: [&str; 5] = ["1/4x", "1/2x", "1x", "2x", "4x"];
    /// The patch's own pattern, or one of those in `lanes.rs`.
    pub const LANES: [&str; 16] = [
        "Own", "Two Halves", "Quarters", "Eighths", "Triplets", "Sixteenth burst", "Call", "Answer", "Dotted", "Speeding up",
        "Slowing down", "Gallop", "Machine", "Long Yoi", "Off-beats", "Open",
    ];
    pub const SPECS: [Spec; COUNT] = [
        pick("mode", "Mode", &MODES, 1, "Retrig: the pattern starts with each new phrase. Song: locked to the song position."),
        pick("speed", "Speed", &SPEEDS, 2, "All the wobbles faster or slower; step lengths stay."),
        pct("smooth", "Smooth", 0.05, "Rounds the corners."),
        pct("depth", "Depth", 1.0, "How deep it wobbles."),
        on("keys", "Rate Keys", true, "The twelve keys from C6 play the wobble's speed live while held."),
        lin("shift", "Rate Shift", (-8.0, 8.0, 0.0), "", "Moves every wobble through the list of speeds, faster to the right. Modulate it for wobbles that speed up."),
        pick("lane", "Lane", &LANES, 0, "Own: the pattern drawn here. The others are ready-made; a song can switch them on the fly."),
    ];
}

pub mod seq {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(MODE, RATE, SMOOTH);
    pub const SPECS: [Spec; COUNT] = [
        pick("mode", "Mode", &wobble::MODES, 1, "Retrig: starts with each new phrase. Song: locked to the song position."),
        pick("rate", "Rate", &RATE_LABELS, RATE_1_16, "Length of one step."),
        pct("smooth", "Smooth", 0.0, "Glides from step to step."),
    ];
}

pub mod chaos {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(RATE, SMOOTH);
    pub const SPECS: [Spec; COUNT] = [
        log("rate", "Rate", (0.05, 50.0, 4.0), 2, "Hz", "How often it wanders."),
        pct("smooth", "Smooth", 0.5, "From jumps to a slow drift."),
    ];
}

pub mod macros {
    use super::*;
    pub const COPIES: usize = 8;
    offsets!(VALUE);
    pub const SPECS: [Spec; COUNT] = [pct("value", "Value", 0.0, "One knob for whatever the matrix sends it to.")];
}

pub mod voice {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(MODE, GLIDE, GLIDE_MODE, TUNE, BEND, VELOCITY, DRIFT, ROUTING);
    pub const MODES: [&str; 3] = ["Mono", "Legato", "Poly"];
    pub const GLIDE_MODES: [&str; 2] = ["Overlap", "Always"];
    pub const SPECS: [Spec; COUNT] = [
        pick("mode", "Mode", &MODES, 0, "Mono restarts envelopes on every note, Legato only on separate ones, Poly plays eight notes."),
        log("glide", "Glide", (1.0, 4000.0, 1.0), 0, "ms", "Time to slide from note to note."),
        pick("glide_mode", "Glide On", &GLIDE_MODES, 0, "Slide only between overlapping notes, or always."),
        lin("tune", "Tune", (-48.0, 48.0, 0.0), "st", "Pitch of everything. Modulate it for dives and lasers."),
        steps("bend", "Bend Range", 0.0, 48.0, 2.0, "Semitones of the pitch wheel."),
        pct("velocity", "Velocity", 0.3, "How much velocity changes loudness."),
        pct("drift", "Drift", 0.0, "Slow analog wandering of the pitch."),
        pct("routing", "Filter Routing", 0.0, "0 %: filters side by side. 100 %: filter 1 into filter 2."),
    ];
}

pub mod dist {
    use super::*;
    pub const COPIES: usize = 2;
    offsets!(ON, KIND, DRIVE, BIAS, TONE, MIX, LOWCUT, BAND);
    pub const KINDS: [&str; 9] = ["Tube", "Soft clip", "Hard clip", "Diode", "Foldback", "Sine fold", "Rectify", "Bitcrush", "Downsample"];
    pub const BANDS: [&str; 4] = ["All", "Low mid", "Mid", "High"];
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        pick("kind", "Kind", &KINDS, 0, "How it breaks up."),
        pct("drive", "Drive", 0.3, "How hard it is hit. Loudness is kept even."),
        bi("bias", "Bias", 0.0, "Pushes it off centre: even harmonics, spit."),
        bi("tone", "Tone", 0.0, "Darker or brighter after the distortion."),
        pct("mix", "Mix", 1.0, "Wet against dry."),
        log("lowcut", "Low Cut", (20.0, 500.0, 20.0), 0, "Hz", "Keeps lows out of the distortion, where detuned waves would turn into rumble. At 20 Hz it is off."),
        pick("band", "Band", &BANDS, 0, "Distorts only 90 to 450 Hz, 450 to 2500 Hz, or what is over 2500 Hz, and leaves the rest alone."),
    ];
}

/// Multiband squash: three bands pushed up and down toward the same level.
pub mod squash {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(ON, DEPTH, UP, DOWN, TIME, LOW, MID, HIGH, CATCH, TILT);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        pct("depth", "Depth", 0.5, "How much of the squash you hear."),
        pct("up", "Upward", 1.0, "Lifts quiet detail."),
        pct("down", "Downward", 1.0, "Holds loud parts down."),
        log("time", "Time", (0.1, 10.0, 1.0), 2, "x", "Faster or slower reactions."),
        lin("low", "Low", (-24.0, 24.0, 0.0), "dB", "Loudness of the low band."),
        lin("mid", "Mid", (-24.0, 24.0, 0.0), "dB", "Loudness of the middle band."),
        lin("high", "High", (-24.0, 24.0, 0.0), "dB", "Loudness of the high band."),
        pct("catch", "Catch", 0.0, "Looks 3 ms ahead and holds the start of a note, which would jump out after a rest."),
        pct("tilt", "Release Tilt", 0.0, "Lets go of the highs sooner than of the lows: bright detail between hits, no pumping sub."),
    ];
}

pub mod hyper {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(ON, RATE, DETUNE, SIZE, MIX);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        log("rate", "Rate", (0.05, 10.0, 0.6), 2, "Hz", "Speed of the movement."),
        pct("detune", "Detune", 0.3, "Depth of the movement."),
        pct("size", "Size", 0.3, "Adds a short, wide space around it."),
        pct("mix", "Mix", 0.4, "Wet against dry."),
    ];
}

pub mod phaser {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(ON, KIND, RATE, DEPTH, CENTER, FEEDBACK, MIX);
    pub const KINDS: [&str; 3] = ["Phaser", "Flanger", "Barber pole"];
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        pick("kind", "Kind", &KINDS, 0, "What sweeps."),
        log("rate", "Rate", (0.02, 20.0, 0.3), 2, "Hz", "Speed of its own sweep."),
        pct("depth", "Depth", 0.5, "Depth of its own sweep. 0 % leaves the centre to the matrix."),
        log("center", "Center", (40.0, 12000.0, 700.0), 0, "Hz", "Middle of the sweep."),
        bi("feedback", "Feedback", 0.4, "Sharpens it."),
        pct("mix", "Mix", 0.5, "Wet against dry."),
    ];
}

pub mod fxfilter {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(ON, KIND, CUTOFF, RESO, DRIVE, MORPH, MIX);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        pick("kind", "Kind", &FILTERS, 14, "What kind of filter."),
        log("cutoff", "Cutoff", (20.0, 20000.0, 800.0), 0, "Hz", "Cutoff."),
        pct("reso", "Resonance", 0.4, "Emphasis at the cutoff."),
        pct("drive", "Drive", 0.0, "Pushes the filter into saturation."),
        pct("morph", "Morph", 0.0, "As in the voice filters."),
        pct("mix", "Mix", 1.0, "Wet against dry."),
    ];
}

pub mod shifter {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(ON, SHIFT, FEEDBACK, MIX);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        lin("shift", "Shift", (-1000.0, 1000.0, 0.0), "Hz", "Moves every frequency by the same amount: metal and robots."),
        pct("feedback", "Feedback", 0.0, "Shifts again and again."),
        pct("mix", "Mix", 0.5, "Wet against dry."),
    ];
}

pub mod eq {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(ON, LOW_FREQ, LOW, MID_FREQ, MID, MID_Q, HIGH_FREQ, HIGH);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        log("low_freq", "Low Freq", (30.0, 600.0, 120.0), 0, "Hz", "Corner of the low shelf."),
        lin("low", "Low", (-18.0, 18.0, 0.0), "dB", "Low shelf."),
        log("mid_freq", "Mid Freq", (100.0, 10000.0, 900.0), 0, "Hz", "Middle of the bell."),
        lin("mid", "Mid", (-18.0, 18.0, 0.0), "dB", "Bell."),
        log("mid_q", "Mid Q", (0.3, 12.0, 1.0), 1, "", "Narrowness of the bell."),
        log("high_freq", "High Freq", (1000.0, 16000.0, 5000.0), 0, "Hz", "Corner of the high shelf."),
        lin("high", "High", (-18.0, 18.0, 0.0), "dB", "High shelf."),
    ];
}

pub mod delay {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(ON, TIME, FEEDBACK, PINGPONG, TONE, DUCK, MIX);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        pick("time", "Time", &RATE_LABELS, 10, "Length of an echo."),
        pct("feedback", "Feedback", 0.35, "How many echoes."),
        pct("pingpong", "Ping Pong", 0.5, "Echoes jump from side to side."),
        bi("tone", "Tone", 0.0, "Echoes get darker, or thinner."),
        pct("duck", "Duck", 0.5, "Echoes step back while you play."),
        pct("mix", "Mix", 0.25, "Loudness of the echoes."),
    ];
}

pub mod reverb {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(ON, SIZE, DECAY, DAMP, LOWCUT, DUCK, MIX);
    pub const SPECS: [Spec; COUNT] = [
        on("on", "On", false, "Turns it on."),
        pct("size", "Size", 0.5, "Size of the space."),
        log("decay", "Decay", (0.1, 20.0, 1.5), 1, "s", "Time to die away."),
        pct("damp", "Damp", 0.4, "Darkens the tail."),
        log("lowcut", "Low Cut", (20.0, 2000.0, 250.0), 0, "Hz", "Keeps the bass out of the space."),
        pct("duck", "Duck", 0.3, "The tail steps back while you play."),
        pct("mix", "Mix", 0.2, "Loudness of the space."),
    ];
}

pub mod master {
    use super::*;
    pub const COPIES: usize = 1;
    offsets!(VOLUME, SPLIT, SPLIT_FREQ, WIDTH, PUMP, PUMP_RATE, PUMP_TIME, CLIP, SUB_ONLY, QUALITY);
    pub const QUALITIES: [&str; 2] = ["Classic", "Clean"];
    pub const SPECS: [Spec; COUNT] = [
        Spec { key: "volume", name: "Volume", min: -60.0, max: 12.0, default: -6.0, shape: Shape::Linear { decimals: 1, unit: "dB" }, hint: "Loudness. All the way down is silence." },
        on("split", "Low Split", true, "Keeps everything under the split in mono and out of the effects."),
        log("split_freq", "Split Freq", (40.0, 400.0, 90.0), 0, "Hz", "Where the split is."),
        pct("width", "Width", 0.5, "0 % mono, 50 % as it is, 100 % extra wide. Above the split only."),
        pct("pump", "Pump", 0.0, "Ducks on the beat, as if a kick pushed it down."),
        pick("pump_rate", "Pump Rate", &RATE_LABELS, RATE_1_4, "How often it ducks, locked to the song."),
        log("pump_time", "Pump Time", (20.0, 1000.0, 180.0), 0, "ms", "Time to come back."),
        pct("clip", "Clip", 0.3, "Drives the output into a soft ceiling. At 0 % a safety limiter still holds 0 dB."),
        on("sub_only", "Sub Owns Lows", false, "With Low Split on, only sources routed Clean are left under the split. The lows of all others go, instead of beating against the sub."),
        pick("quality", "Quality", &QUALITIES, 0, "Clean: twice the oversampling and smoother curves, so that hard drive adds no fizz. Classic: the first Growl, grit included."),
    ];
}

/// A run of parameters that belong together, `copies` times over.
#[derive(Debug)]
pub struct Block {
    /// Key prefix ("osc"); copies are numbered from 1 when there are several.
    pub key: &'static str,
    pub name: &'static str,
    pub specs: &'static [Spec],
    pub copies: usize,
    /// Index of the first parameter.
    pub first: usize,
    /// Host id of the first parameter; each copy has [`Block::ids`] ids to itself.
    pub id: u32,
}

impl Block {
    pub const fn len(&self) -> usize {
        self.specs.len()
    }
    pub const fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }
    /// Ids set aside for each copy.
    pub const fn ids(&self) -> u32 {
        50
    }
    /// Index in the table of parameter `offset` of copy `copy` (from 0).
    pub const fn at(&self, copy: usize, offset: usize) -> usize {
        self.first + copy * self.specs.len() + offset
    }
    #[cfg(test)]
    const fn end(&self) -> usize {
        self.first + self.copies * self.specs.len()
    }
}

macro_rules! blocks {
    ($($konst:ident $module:ident $name:literal $id:literal after $previous:expr;)+) => {
        $(pub static $konst: Block = Block {
            key: stringify!($module), name: $name, specs: &$module::SPECS, copies: $module::COPIES, first: $previous, id: $id,
        };)+
        /// Every block, in table order.
        pub static BLOCKS: [&Block; [$($id),+].len()] = [$(&$konst),+];
    };
}

const fn after(copies: usize, count: usize, first: usize) -> usize {
    first + copies * count
}
const OSC_END: usize = after(osc::COPIES, osc::COUNT, 0);
const SUB_END: usize = after(sub::COPIES, sub::COUNT, OSC_END);
const NOISE_END: usize = after(noise::COPIES, noise::COUNT, SUB_END);
const FILTER_END: usize = after(filter::COPIES, filter::COUNT, NOISE_END);
const ENV_END: usize = after(env::COPIES, env::COUNT, FILTER_END);
const LFO_END: usize = after(lfo::COPIES, lfo::COUNT, ENV_END);
const WOBBLE_END: usize = after(wobble::COPIES, wobble::COUNT, LFO_END);
const SEQ_END: usize = after(seq::COPIES, seq::COUNT, WOBBLE_END);
const CHAOS_END: usize = after(chaos::COPIES, chaos::COUNT, SEQ_END);
const MACRO_END: usize = after(macros::COPIES, macros::COUNT, CHAOS_END);
const VOICE_END: usize = after(voice::COPIES, voice::COUNT, MACRO_END);
const DIST_END: usize = after(dist::COPIES, dist::COUNT, VOICE_END);
const SQUASH_END: usize = after(squash::COPIES, squash::COUNT, DIST_END);
const HYPER_END: usize = after(hyper::COPIES, hyper::COUNT, SQUASH_END);
const PHASER_END: usize = after(phaser::COPIES, phaser::COUNT, HYPER_END);
const FXFILTER_END: usize = after(fxfilter::COPIES, fxfilter::COUNT, PHASER_END);
const SHIFTER_END: usize = after(shifter::COPIES, shifter::COUNT, FXFILTER_END);
const EQ_END: usize = after(eq::COPIES, eq::COUNT, SHIFTER_END);
const DELAY_END: usize = after(delay::COPIES, delay::COUNT, EQ_END);
const REVERB_END: usize = after(reverb::COPIES, reverb::COUNT, DELAY_END);
/// Number of parameters.
pub const PARAMS: usize = after(master::COPIES, master::COUNT, REVERB_END);

blocks! {
    OSC osc "Osc" 1000 after 0;
    SUB sub "Sub" 1200 after OSC_END;
    NOISE noise "Noise" 1300 after SUB_END;
    FILTER filter "Filter" 1400 after NOISE_END;
    ENV env "Env" 1600 after FILTER_END;
    LFO lfo "LFO" 1800 after ENV_END;
    WOBBLE wobble "Wobble" 2100 after LFO_END;
    SEQ seq "Steps" 2200 after WOBBLE_END;
    CHAOS chaos "Chaos" 2300 after SEQ_END;
    MACROS macros "Macro" 2400 after CHAOS_END;
    VOICE voice "Voice" 2900 after MACRO_END;
    DIST dist "Distortion" 3000 after VOICE_END;
    SQUASH squash "Squash" 3200 after DIST_END;
    HYPER hyper "Hyper" 3300 after SQUASH_END;
    PHASER phaser "Phaser" 3400 after HYPER_END;
    FXFILTER fxfilter "FX Filter" 3500 after PHASER_END;
    SHIFTER shifter "Shifter" 3600 after FXFILTER_END;
    EQ eq "EQ" 3700 after SHIFTER_END;
    DELAY delay "Delay" 3800 after EQ_END;
    REVERB reverb "Reverb" 3900 after DELAY_END;
    MASTER master "Master" 4000 after REVERB_END;
}

/// One row of the table.
#[derive(Debug)]
pub struct Param {
    /// Stable host id.
    pub id: u32,
    /// Stable saved-state key: "osc1_pos", "sub_level", "macro3".
    pub key: String,
    /// Full name for the host: "Osc 1 Position", "Macro 3".
    pub name: String,
    pub spec: Spec,
    pub block: &'static Block,
    pub copy: usize,
    pub offset: usize,
}

impl Param {
    /// Whether the matrix may move it: everything that is not a switch or a list, and the synced
    /// rates (which move through their list).
    pub fn modulatable(&self) -> bool {
        !self.spec.is_stepped() || matches!(self.spec.shape, Shape::Choice(labels) if labels.len() == RATE_LABELS.len() && labels[0] == RATE_LABELS[0])
    }
    /// Whether each voice has its own value (otherwise the newest voice's modulation counts).
    pub fn per_voice(&self) -> bool {
        self.block.first < VOICE_END && !matches!(self.block.key, "macros" | "wobble" | "seq" | "chaos")
    }
}

static TABLE: LazyLock<Vec<Param>> = LazyLock::new(|| {
    let mut table = Vec::with_capacity(PARAMS);
    for block in BLOCKS {
        for copy in 0..block.copies {
            for (offset, spec) in block.specs.iter().enumerate() {
                let number = if block.copies > 1 { format!("{}", copy + 1) } else { String::new() };
                let spaced = if number.is_empty() { String::new() } else { format!(" {number}") };
                let (key, name) = if block.key == "macros" {
                    (format!("macro{number}"), format!("Macro {number}"))
                } else {
                    (format!("{}{number}_{}", block.key, spec.key), format!("{}{spaced} {}", block.name, spec.name))
                };
                let mut spec = *spec;
                // A new sound, or a host's "reset to default", is never silent: oscillator 1 is on.
                if block.key == "osc" && copy == 0 && offset == osc::ON {
                    spec.default = 1.0;
                }
                table.push(Param { id: block.id + block.ids() * copy as u32 + offset as u32, key, name, spec, block, copy, offset });
            }
        }
    }
    table
});

/// The whole table. Built on first use: call it once off the audio thread before audio starts.
pub fn table() -> &'static [Param] {
    &TABLE
}

pub fn index_of(key: &str) -> Option<usize> {
    table().iter().position(|p| p.key == key)
}

/// Plain values of every parameter.
pub type Values = [f32; PARAMS];

pub fn defaults() -> Values {
    std::array::from_fn(|i| table()[i].spec.default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_table_is_consistent() {
        let t = table();
        assert_eq!(t.len(), PARAMS);
        assert_eq!(MASTER.end(), PARAMS);
        assert_eq!(t.iter().map(|p| p.id).collect::<HashSet<_>>().len(), PARAMS, "ids are unique");
        assert_eq!(t.iter().map(|p| &p.key).collect::<HashSet<_>>().len(), PARAMS, "keys are unique");
        for pair in BLOCKS.windows(2) {
            assert_eq!(pair[0].end(), pair[1].first, "{}", pair[1].key);
            assert!(pair[0].id + pair[0].ids() * pair[0].copies as u32 <= pair[1].id, "{}", pair[1].key);
        }
        for p in t {
            let s = &p.spec;
            assert!(s.min < s.max && s.sanitize(s.default) == s.default, "{}", p.key);
            assert!((s.len_ok()), "{}", p.key);
            assert_eq!(index_of(&p.key), Some(p.block.at(p.copy, p.offset)));
        }
        assert_eq!(t[OSC.at(1, osc::POS)].key, "osc2_pos");
        assert_eq!(t[OSC.at(1, osc::POS)].name, "Osc 2 Position");
        assert_eq!(t[MACROS.at(2, 0)].key, "macro3");
        assert_eq!(t[MASTER.at(0, master::CLIP)].name, "Master Clip");
        assert!(t[LFO.at(0, lfo::RATE)].modulatable());
        assert!(!t[LFO.at(0, lfo::MODE)].modulatable());
    }

    trait LenOk {
        fn len_ok(&self) -> bool;
    }
    impl LenOk for Spec {
        fn len_ok(&self) -> bool {
            !matches!(self.shape, Shape::Log { .. }) || self.min > 0.0
        }
    }

    #[test]
    fn synced_rates_go_from_slow_to_fast() {
        assert!(RATE_BEATS.windows(2).all(|w| w[0] > w[1]));
        assert_eq!(RATE_BEATS[RATE_1_16], 0.25);
        assert_eq!(RATE_LABELS[RATE_1_8], "1/8");
    }
}
