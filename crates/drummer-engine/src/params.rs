//! Every parameter of the kit. A kit is nothing but these values, so whatever can be heard can be automated, saved and
//! drawn from one flat table.
//!
//! Indices are for the running program only. Saved kits use the keys and hosts use the ids; both are permanent.
//! What changes a drum itself (sizes, tuning, damping, wires, stick) counts from the next stroke on it; levels,
//! microphones, the room and the foot follow at once.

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

const SEMITONES: Shape = Shape::Linear { decimals: 1, unit: "st" };
const INCHES: Shape = Shape::Linear { decimals: 1, unit: "in" };
const SECONDS: Shape = Shape::Log { decimals: 2, unit: "s" };
const DB: Shape = Shape::Linear { decimals: 1, unit: "dB" };
/// A fader at this level is shut.
pub const SHUT: f32 = -60.0;

const fn param(id: u32, module: &'static str, spec: Spec) -> Param {
    Param { id, spec, module }
}

const fn spec(key: &'static str, name: &'static str, (min, max): (f32, f32), default: f32, shape: Shape, hint: &'static str) -> Spec {
    Spec { key, name, min, max, default, shape, hint }
}

const fn percent(key: &'static str, name: &'static str, default: f32, hint: &'static str) -> Spec {
    spec(key, name, (0.0, 1.0), default, Shape::Percent, hint)
}

const fn tune(key: &'static str, name: &'static str, default: f32) -> Spec {
    spec(key, name, (-8.0, 8.0), default, SEMITONES, "How tight the heads are, or how high the metal is; 0 is where this size sits well.")
}

const fn level(key: &'static str, name: &'static str) -> Spec {
    spec(key, name, (-24.0, 12.0), 0.0, DB, "How loud it is in every microphone.")
}

macro_rules! table {
    ($($name:ident = $id:literal, $module:literal, $spec:expr;)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[repr(usize)]
        enum Index { $($name,)* Count }
        $(pub const $name: usize = Index::$name as usize;)*
        pub const COUNT: usize = Index::Count as usize;
        pub static TABLE: [Param; COUNT] = [$(param($id, $module, $spec),)*];
    };
}

table! {
    KICK_SIZE = 100, "Kick", spec("kick_size", "Kick Size", (16.0, 26.0), 22.0, INCHES, "Across the head: small is quick and round, large is slow and deep.");
    KICK_TUNE = 101, "Kick", tune("kick_tune", "Kick Tune", 0.0);
    KICK_DAMPING = 102, "Kick", percent("kick_damping", "Kick Damping", 0.35, "The pillow against the head: it takes the high notes first, then the ring.");
    KICK_RING = 103, "Kick", spec("kick_ring", "Kick Ring", (0.08, 1.5), 0.4, SECONDS, "How long the low note rings if nothing lies on the head.");
    KICK_FRONT = 104, "Kick", percent("kick_front", "Kick Front", 0.4, "The front head: off, with a hole in it, or closed, which is rounder and rings on.");
    KICK_BEATER = 105, "Kick", percent("kick_beater", "Kick Beater", 0.4, "What hits it: soft wool, felt, hard felt, then wood.");
    KICK_BURY = 106, "Kick", percent("kick_bury", "Kick Bury", 0.4, "Whether the beater jumps back or is left on the head, which chokes the note.");
    KICK_SLAP = 107, "Kick", percent("kick_slap", "Kick Slap", 0.4, "How near the microphone is to the beater: the knock on top of the weight.");
    KICK_BEND = 108, "Kick", percent("kick_bend", "Kick Bend", 0.4, "How much a hard hit stretches the head, so that it starts sharp and falls.");
    KICK_LEVEL = 109, "Kick", level("kick_level", "Kick Level");

    SNARE_DEPTH = 120, "Snare", spec("snare_depth", "Snare Depth", (3.0, 8.0), 5.5, INCHES, "Height of the shell: shallow speaks quickly, deep has more weight under it.");
    SNARE_TUNE = 121, "Snare", tune("snare_tune", "Snare Tune", 1.0);
    SNARE_DAMPING = 122, "Snare", percent("snare_damping", "Snare Damping", 0.35, "Tape or a wallet on the head: it takes the high rings first, then the note.");
    SNARE_RING = 123, "Snare", spec("snare_ring", "Snare Ring", (0.06, 2.0), 0.8, SECONDS, "How long the heads ring if nothing lies on them.");
    SNARE_SHELL = 124, "Snare", percent("snare_shell", "Snare Shell", 0.4, "Wood, dry and warm, to bell metal, with a ring of its own.");
    SNARE_BOTTOM = 125, "Snare", percent("snare_bottom", "Snare Bottom", 0.5, "How tight the lower head is against the upper: slack is fat, tight is crisp.");
    WIRES = 126, "Snare", percent("wires", "Wires", 0.9, "How many strands lie on the lower head; at 0 they are off.");
    STRAINER = 127, "Snare", percent("strainer", "Strainer", 0.5, "How firmly the wires are pulled up: loose rattles on, tight stops at once.");
    RIM = 128, "Snare", spec("rim", "Snare Rim", (0.0, 0.35), 0.2, Shape::Percent, "How much of the stick a hard backbeat also lands on the hoop.");
    SNARE_BEND = 129, "Snare", percent("snare_bend", "Snare Bend", 0.5, "How much a hard hit stretches the head, so that it starts sharp and falls.");
    SNARE_LEVEL = 130, "Snare", level("snare_level", "Snare Level");

    TOMS_SIZE = 140, "Toms", spec("toms_size", "Toms Size", (-3.0, 3.0), 0.0, INCHES, "All four larger or smaller than 10, 12, 14 and 16 inches.");
    TOMS_TUNE = 141, "Toms", tune("toms_tune", "Toms Tune", 0.0);
    TOMS_DAMPING = 142, "Toms", percent("toms_damping", "Toms Damping", 0.25, "Tape or a cloth on the heads: it takes the high rings first, then the note.");
    TOMS_RING = 143, "Toms", spec("toms_ring", "Toms Ring", (0.1, 3.0), 1.1, SECONDS, "How long the notes ring if nothing lies on the heads.");
    TOMS_BOTTOM = 144, "Toms", percent("toms_bottom", "Toms Bottom", 0.7, "The lower heads: off, as on concert toms, or on, which makes the notes longer and rounder.");
    TOMS_BEND = 145, "Toms", percent("toms_bend", "Toms Bend", 0.35, "How much a hard hit stretches the head, so that it starts sharp and falls.");
    TOMS_LEVEL = 146, "Toms", level("toms_level", "Toms Level");

    HAT_FOOT = 160, "Hats", percent("hat_foot", "Hat Foot", 0.0, "How far the foot is off the pedal: what the closed-hat key plays at. Moving it moves the hats while they ring.");
    HATS_TUNE = 161, "Hats", tune("hats_tune", "Hats Tune", 0.0);
    HATS_DAMPING = 162, "Hats", percent("hats_damping", "Hats Damping", 0.4, "Tape under the cymbals: how soon the open pair dies.");
    HATS_WEIGHT = 163, "Hats", percent("hats_weight", "Hats Weight", 0.45, "Thin and dark to heavy and cutting.");
    HATS_TONE = 164, "Hats", percent("hats_tone", "Hats Tone", 0.55, "Old and dull to new and bright.");
    HATS_SIZZLE = 165, "Hats", percent("hats_sizzle", "Hats Sizzle", 0.4, "How much the two chatter against each other while they nearly touch.");
    HATS_LEVEL = 166, "Hats", level("hats_level", "Hats Level");

    CRASH_SIZE = 180, "Cymbals", spec("crash_size", "Crash Size", (13.0, 19.0), 16.0, INCHES, "The first crash; the second is an inch and a half larger.");
    CRASH_WEIGHT = 181, "Cymbals", percent("crash_weight", "Crash Weight", 0.35, "Thin (dark, opens at once) to heavy (cutting, slow to open).");
    CRASH_TONE = 182, "Cymbals", percent("crash_tone", "Crash Tone", 0.7, "Old and dull to new and bright; for the splash too.");
    RIDE_SIZE = 183, "Cymbals", spec("ride_size", "Ride Size", (18.0, 24.0), 20.0, INCHES, "Across the ride.");
    RIDE_WEIGHT = 184, "Cymbals", percent("ride_weight", "Ride Weight", 0.6, "Thin and washy to heavy with a clear ping.");
    RIDE_TONE = 185, "Cymbals", percent("ride_tone", "Ride Tone", 0.5, "Old and dull to new and bright.");
    CYMBALS_TUNE = 186, "Cymbals", tune("cymbals_tune", "Cymbals Tune", 0.0);
    CYMBALS_DAMPING = 187, "Cymbals", percent("cymbals_damping", "Cymbals Damping", 0.2, "Tape and felt: how soon they die.");
    CYMBALS_BLOOM = 188, "Cymbals", percent("cymbals_bloom", "Cymbals Bloom", 0.6, "How far a hard hit on a crash sets the high part going after the low one.");
    CYMBALS_AIR = 189, "Cymbals", spec("cymbals_air", "Cymbals Air", (0.0, 9.0), 4.0, DB, "What the pair above gets more of what is above some 8 kHz, of crashes, ride, splash and hats.");
    CYMBALS_LEVEL = 190, "Cymbals", level("cymbals_level", "Cymbals Level");

    TIP = 200, "Playing", percent("tip", "Stick Tip", 0.4, "How hard the sticks are: fat wood to thin nylon.");
    HANDS = 201, "Playing", percent("hands", "Hands", 0.6, "How much the left hand differs from the right in quick strokes: softer, elsewhere, a little late.");
    VARY = 202, "Playing", percent("vary", "Vary", 0.6, "How much two strokes differ in place and force.");
    SEED = 203, "Playing", spec("seed", "Seed", (1.0, 99.0), 1.0, Shape::Steps, "Which of all drummers: the same number plays the same again.");
    BUZZ = 204, "Playing", percent("buzz", "Buzz", 0.3, "How much the kick and the toms shake the snare's wires, and each other.");

    MIC_CLOSE = 220, "Microphones", spec("mic_close", "Mic Close", (SHUT, 6.0), 0.0, DB, "The microphones right at kick, snare, hats and toms.");
    MIC_OVER = 221, "Microphones", spec("mic_over", "Mic Over", (SHUT, 6.0), -5.0, DB, "The pair above the kit, which alone hears crashes and ride.");
    MIC_ROOM = 222, "Microphones", spec("mic_room", "Mic Room", (SHUT, 6.0), -14.0, DB, "The pair across the room.");
    BLEED = 223, "Microphones", percent("bleed", "Bleed", 0.6, "How much the close microphones hear of the drums next to theirs.");
    ROOM_SIZE = 224, "Microphones", percent("room_size", "Room Size", 0.3, "A booth to a small hall.");
    ROOM_DECAY = 225, "Microphones", spec("room_decay", "Room Decay", (0.1, 2.5), 0.45, SECONDS, "How long the room rings.");

    VOLUME = 240, "Output", spec("volume", "Volume", (SHUT, 12.0), 0.0, DB, "How loud the main output is.");
    DIRECT = 241, "Output", spec("direct", "Direct outs", (0.0, 1.0), 0.0, Shape::Toggle, "Sends each microphone also to an output of its own, before the three faders and the volume.");
}

/// Faders whose lowest value is silence.
pub const FADERS: [usize; 4] = [MIC_CLOSE, MIC_OVER, MIC_ROOM, VOLUME];

pub fn defaults() -> Values {
    std::array::from_fn(|i| TABLE[i].spec.default)
}

/// Index of the parameter with this key.
pub fn index_of(key: &str) -> Option<usize> {
    TABLE.iter().position(|p| p.spec.key == key)
}

pub fn on(v: &Values, i: usize) -> bool {
    v[i] >= 0.5
}

/// A level in dB as a gain; a shut fader lets nothing through.
pub fn gain(db: f32) -> f32 {
    if db <= SHUT { 0.0 } else { 10f32.powf(db / 20.0) }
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
            assert!(TABLE.iter().filter(|q| q.spec.name == s.name).count() == 1, "name {} is used twice", s.name);
        }
        assert_eq!((TABLE[HAT_FOOT].spec.name, TABLE[DIRECT].spec.key), ("Hat Foot", "direct"));
    }
}
