//! The factory sounds of the played drums, and the kits made from them.

use crate::factory::{make, Settings};
use crate::{factory, KitSounds, Model, Sound};
use std::sync::OnceLock;
use Model::{HandDrum, PlayedCymbal, PlayedHat, PlayedKick, PlayedSnare, PlayedTom, Stick};

/// Every factory sound of the played models, grouped by model; the first of each is its default.
pub const SOUNDS: [(&str, Model, Settings); 51] = [
    ("Seventies kick", PlayedKick, &[]),
    ("One-drop kick", PlayedKick, ONE_DROP_KICK),
    ("Old break kick", PlayedKick, BREAK_KICK),
    ("Jazz kick", PlayedKick, JAZZ_KICK),
    ("Two-tone kick", PlayedKick, TWO_TONE_KICK),
    ("Big rock kick", PlayedKick, ROCK_KICK),
    ("Pillow kick", PlayedKick, &[("tune", -1.0), ("decay", 0.32), ("muffle", 0.7), ("front", 0.0), ("beater", 0.2), ("bury", 0.7), ("place", 0.09), ("bend", 0.4), ("slap", 0.34), ("mic", 0.28), ("drive", 0.23), ("level", 0.6)]),
    ("Seventies snare", PlayedSnare, &[]),
    ("One-drop snare", PlayedSnare, ONE_DROP_SNARE),
    ("Break snare", PlayedSnare, BREAK_SNARE),
    ("Jazz snare", PlayedSnare, JAZZ_SNARE),
    ("Piccolo", PlayedSnare, PICCOLO),
    ("Fat wallet snare", PlayedSnare, FAT_SNARE),
    ("Rim shot", PlayedSnare, RIM_SHOT),
    ("Two-tone snare", PlayedSnare, TWO_TONE_SNARE),
    ("Wires off", PlayedSnare, WIRES_OFF),
    ("Brush tap", PlayedSnare, BRUSH_TAP),
    ("Brush sweep", PlayedSnare, BRUSH_SWEEP),
    ("Dead tom", PlayedTom, &[]),
    ("Dead floor tom", PlayedTom, &[("size", 16.0), ("decay", 0.9), ("level", -1.8)]),
    ("Dead high tom", PlayedTom, &[("size", 10.0), ("decay", 0.6)]),
    ("Open tom", PlayedTom, &[("size", 12.0), ("decay", 1.4), ("muffle", 0.08), ("bottom", 0.8), ("mic", 0.5), ("level", -3.1)]),
    ("Open floor tom", PlayedTom, &[("size", 16.0), ("decay", 1.9), ("muffle", 0.08), ("bottom", 0.8), ("mic", 0.5), ("level", -3.4)]),
    ("Timbale", PlayedTom, TIMBALE),
    ("Timbale rim shot", PlayedTom, &[("tune", 7.0), ("size", 13.0), ("decay", 0.6), ("muffle", 0.05), ("bottom", 0.0), ("shell", 0.9), ("rim", 0.7), ("tip", 0.8), ("place", 0.6), ("bend", 0.15), ("level", -7.0)]),
    ("Dry hat", PlayedHat, &[]),
    ("Tight hat", PlayedHat, &[("open", 0.0), ("edge", 0.2), ("level", 3.6)]),
    ("Loose hat", PlayedHat, &[("open", 0.3), ("edge", 0.6), ("sizzle", 0.6), ("level", 0.3)]),
    ("Half-open hat", PlayedHat, &[("open", 0.55), ("edge", 0.75), ("sizzle", 0.7), ("level", -1.8)]),
    ("Open hat", PlayedHat, OPEN_HAT),
    ("Foot hat", PlayedHat, FOOT_HAT),
    ("Foot splash", PlayedHat, &[("with", 2.0), ("open", 0.8), ("sizzle", 0.3), ("level", -0.6)]),
    ("Crash", PlayedCymbal, &[]),
    ("Old dark crash", PlayedCymbal, DARK_CRASH),
    ("Bright crash", PlayedCymbal, BRIGHT_CRASH),
    ("Ride", PlayedCymbal, RIDE),
    ("Dark ride", PlayedCymbal, DARK_RIDE),
    ("Ride bell", PlayedCymbal, &[("size", 20.0), ("decay", 6.0), ("weight", 0.7), ("place", 1.0), ("tip", 0.2), ("bloom", 0.1), ("level", 3.0)]),
    ("Splash", PlayedCymbal, &[("size", 10.0), ("decay", 1.0), ("weight", 0.15), ("bloom", 0.5), ("tone", 0.6), ("level", -3.0)]),
    ("Rivet ride", PlayedCymbal, &[("size", 21.0), ("decay", 6.0), ("weight", 0.4), ("place", 0.5), ("tip", 0.5), ("bloom", 0.2), ("tone", 0.35), ("rivets", 0.6), ("level", -0.8)]),
    ("Side stick", Stick, &[]),
    ("Rim", Stick, &[("kind", 1.0), ("level", -1.8)]),
    ("Sticks", Stick, &[("kind", 2.0), ("level", 1.8)]),
    ("Clave", Stick, &[("kind", 3.0), ("level", 0.4)]),
    ("Woodblock", Stick, &[("kind", 4.0)]),
    ("Cowbell", Stick, &[("kind", 5.0), ("level", -0.3)]),
    ("Hands", Stick, HANDS),
    ("Conga", HandDrum, &[]),
    ("Conga slap", HandDrum, &[("stroke", 1.0), ("place", 0.8), ("skin", 0.5), ("level", -4.1)]),
    ("Bongo", HandDrum, &[("size", 7.5), ("decay", 0.3), ("place", 0.7), ("skin", 0.6), ("air", 0.2), ("level", 2.1)]),
    ("Low hand drum", HandDrum, &[("size", 17.0), ("tune", -2.0), ("decay", 0.9), ("stroke", 2.0), ("place", 0.2), ("air", 0.8), ("skin", 0.25), ("level", -2.1)]),
];

const ONE_DROP_KICK: Settings = &[("tune", -1.0), ("decay", 0.6), ("muffle", 0.38), ("front", 0.45), ("beater", 0.12), ("bury", 0.4), ("place", 0.085), ("bend", 0.33), ("slap", 0.35), ("mic", 0.3), ("drive", 0.33), ("level", 1.3)];
const BREAK_KICK: Settings = &[("tune", 2.5), ("size", 19.0), ("decay", 0.3), ("muffle", 0.2), ("front", 1.0), ("beater", 0.5), ("bury", 0.22), ("place", 0.4), ("bend", 0.2), ("slap", 0.38), ("mic", 0.5), ("drive", 0.47), ("level", -0.6)];
const JAZZ_KICK: Settings = &[("tune", 2.0), ("size", 18.0), ("decay", 0.8), ("muffle", 0.07), ("front", 1.0), ("beater", 0.15), ("bury", 0.0), ("place", 0.235), ("bend", 0.235), ("slap", 0.35), ("mic", 0.4), ("drive", 0.15)];
const TWO_TONE_KICK: Settings = &[("tune", 2.0), ("size", 20.0), ("decay", 0.24), ("muffle", 0.35), ("front", 0.15), ("beater", 0.4), ("bury", 0.6), ("place", 0.1), ("bend", 0.6), ("slap", 0.55), ("mic", 0.25), ("drive", 0.42), ("level", -2.4)];
const ROCK_KICK: Settings = &[("tune", -1.0), ("size", 24.0), ("decay", 0.35), ("muffle", 0.15), ("front", 0.3), ("beater", 0.35), ("bury", 0.38), ("place", 0.08), ("bend", 0.5), ("slap", 0.47), ("mic", 0.29), ("drive", 0.5), ("level", -1.4)];

const ONE_DROP_SNARE: Settings = &[("tune", 4.0), ("decay", 0.5), ("muffle", 0.32), ("depth", 5.0), ("shell", 0.9), ("bottom", 0.55), ("wires", 0.5), ("strainer", 0.65), ("rim", 0.36), ("tip", 0.6), ("place", 0.45), ("mic", 0.35), ("drive", 0.2), ("level", -4.5)];
const BREAK_SNARE: Settings = &[("tune", 1.0), ("decay", 0.55), ("muffle", 0.17), ("depth", 5.0), ("shell", 0.4), ("bottom", 0.55), ("wires", 0.92), ("strainer", 0.4), ("rim", 0.08), ("tip", 0.64), ("place", 0.42), ("bend", 0.2), ("mic", 0.4), ("drive", 0.45), ("level", -1.8)];
const JAZZ_SNARE: Settings = &[("tune", 2.5), ("decay", 0.7), ("muffle", 0.22), ("depth", 5.0), ("shell", 0.2), ("bottom", 0.45), ("wires", 0.9), ("strainer", 0.15), ("rim", 0.14), ("tip", 0.4), ("place", 0.12), ("mic", 0.5), ("drive", 0.0), ("level", -5.5)];
const PICCOLO: Settings = &[("tune", 6.0), ("decay", 0.6), ("muffle", 0.1), ("depth", 3.5), ("shell", 0.9), ("bottom", 0.55), ("wires", 0.85), ("strainer", 0.6), ("rim", 0.34), ("tip", 0.65), ("place", 0.45), ("mic", 0.35), ("drive", 0.2), ("level", -4.5)];
const FAT_SNARE: Settings = &[("tune", -3.0), ("decay", 0.44), ("muffle", 0.8), ("depth", 7.0), ("shell", 0.1), ("bottom", 0.42), ("wires", 0.95), ("strainer", 0.25), ("tip", 0.35), ("place", 0.12), ("drive", 0.37), ("level", -1.4)];
const RIM_SHOT: Settings = &[("tune", 2.5), ("decay", 0.7), ("muffle", 0.22), ("shell", 0.6), ("wires", 0.8), ("strainer", 0.45), ("rim", 0.5), ("tip", 0.6), ("place", 0.4), ("level", -4.7)];
const TWO_TONE_SNARE: Settings = &[("tune", 4.5), ("decay", 0.4), ("muffle", 0.4), ("depth", 5.0), ("shell", 0.5), ("bottom", 0.4), ("wires", 1.0), ("strainer", 0.47), ("rim", 0.34), ("tip", 0.72), ("place", 0.16), ("level", -4.7)];
const WIRES_OFF: Settings = &[("tune", 3.5), ("decay", 0.7), ("muffle", 0.18), ("shell", 0.6), ("wires", 0.0), ("rim", 0.15), ("place", 0.4), ("level", -4.3)];
const BRUSH_TAP: Settings = &[("tune", 2.0), ("decay", 0.4), ("muffle", 0.2), ("shell", 0.2), ("wires", 0.6), ("strainer", 0.35), ("with", 1.0), ("place", 0.3), ("mic", 0.4), ("drive", 0.0), ("level", -6.0)];
const BRUSH_SWEEP: Settings = &[("tune", 2.0), ("decay", 0.4), ("muffle", 0.2), ("shell", 0.2), ("wires", 0.6), ("strainer", 0.35), ("with", 2.0), ("place", 0.4), ("mic", 0.4), ("drive", 0.0), ("level", -7.2)];

const TIMBALE: Settings = &[("tune", 7.0), ("size", 13.0), ("decay", 0.7), ("muffle", 0.05), ("bottom", 0.0), ("shell", 0.9), ("rim", 0.12), ("tip", 0.6), ("place", 0.45), ("bend", 0.15), ("level", -3.6)];

const OPEN_HAT: Settings = &[("open", 0.85), ("decay", 2.6), ("edge", 0.6), ("sizzle", 0.45)];
const FOOT_HAT: Settings = &[("open", 0.0), ("with", 1.0), ("level", 2.7)];

const DARK_CRASH: Settings = &[("tune", -2.0), ("size", 18.0), ("decay", 4.5), ("weight", 0.2), ("bloom", 0.65), ("trash", 0.3), ("tone", 0.25), ("level", -3.1)];
const BRIGHT_CRASH: Settings = &[("tune", 1.0), ("size", 16.0), ("decay", 3.5), ("weight", 0.45), ("bloom", 0.6), ("tone", 0.75), ("level", 1.6)];
const RIDE: Settings = &[("size", 20.0), ("decay", 6.0), ("weight", 0.65), ("place", 0.45), ("tip", 0.55), ("bloom", 0.15), ("tone", 0.5), ("level", 0.3)];
const DARK_RIDE: Settings = &[("tune", -2.0), ("size", 22.0), ("decay", 6.0), ("weight", 0.35), ("place", 0.5), ("tip", 0.45), ("bloom", 0.25), ("trash", 0.2), ("tone", 0.3), ("level", -1.1)];

const HANDS: Settings = &[("kind", 6.0), ("mic", 0.4), ("level", -2.6)];

/// Names of the sixteen pads: a General MIDI drum map from key 36.
const PADS: [&str; 16] = [
    "Kick", "Side stick", "Snare", "Clap", "Snare 2", "Floor tom", "Closed hat", "Floor tom 2", "Pedal hat", "Low tom", "Open hat",
    "Mid tom", "High-mid tom", "Crash", "High tom", "Ride",
];

type Part = (Model, Settings);

const DRY_SEVENTIES: [Part; 16] = [
    (PlayedKick, &[]),
    (Stick, &[]),
    (PlayedSnare, &[]),
    (Stick, HANDS),
    (PlayedSnare, ONE_DROP_SNARE),
    (PlayedTom, &[("size", 17.0), ("decay", 0.9), ("level", -1.6)]),
    (PlayedHat, &[]),
    (PlayedTom, &[("size", 16.0), ("decay", 0.85), ("level", -1.7)]),
    (PlayedHat, FOOT_HAT),
    (PlayedTom, &[("size", 14.0), ("level", -1.8)]),
    (PlayedHat, OPEN_HAT),
    (PlayedTom, &[("size", 13.0), ("level", -1.7)]),
    (PlayedTom, &[("size", 12.0), ("level", -0.9)]),
    (PlayedCymbal, &[]),
    (PlayedTom, &[("size", 10.0)]),
    (PlayedCymbal, RIDE),
];

const ONE_DROP: [Part; 16] = [
    (PlayedKick, ONE_DROP_KICK),
    (Stick, &[("hollow", 0.65), ("hard", 0.4)]),
    (PlayedSnare, ONE_DROP_SNARE),
    (Stick, HANDS),
    (PlayedTom, TIMBALE),
    (PlayedTom, &[("size", 17.0), ("tune", -1.0), ("muffle", 0.6), ("bottom", 0.2), ("level", -2.6)]),
    (PlayedHat, &[("open", 0.18), ("edge", 0.35), ("tone", 0.35), ("level", 0.6)]),
    (PlayedTom, &[("size", 16.0), ("muffle", 0.6), ("bottom", 0.2), ("level", -1.7)]),
    (PlayedHat, &[("open", 0.0), ("with", 1.0), ("tone", 0.35), ("level", 3.5)]),
    (PlayedTom, &[("size", 14.0), ("muffle", 0.6), ("bottom", 0.2), ("level", -1.5)]),
    (PlayedHat, &[("open", 0.6), ("edge", 0.6), ("tone", 0.35), ("sizzle", 0.6)]),
    (PlayedTom, &[("size", 13.0), ("muffle", 0.55), ("bottom", 0.2), ("level", -0.5)]),
    (PlayedTom, &[("size", 12.0), ("muffle", 0.5), ("bottom", 0.1), ("level", -0.8)]),
    (PlayedCymbal, DARK_CRASH),
    (PlayedTom, &[("size", 10.0), ("muffle", 0.5), ("bottom", 0.1), ("level", -1.0)]),
    (PlayedCymbal, DARK_RIDE),
];

const BREAK_ROOM: [Part; 16] = [
    (PlayedKick, BREAK_KICK),
    (Stick, &[("mic", 0.5), ("ring", 0.4)]),
    (PlayedSnare, BREAK_SNARE),
    (Stick, &[("kind", 6.0), ("mic", 0.6), ("level", -1.4)]),
    (PlayedSnare, RIM_SHOT),
    (PlayedTom, &[("size", 16.0), ("decay", 1.5), ("muffle", 0.15), ("bottom", 0.8), ("mic", 0.5), ("drive", 0.3), ("level", -3.1)]),
    (PlayedHat, &[("open", 0.15), ("edge", 0.5), ("mic", 0.5), ("drive", 0.25), ("level", -1.4)]),
    (PlayedTom, &[("size", 15.0), ("decay", 1.4), ("muffle", 0.15), ("bottom", 0.8), ("mic", 0.5), ("drive", 0.3), ("level", -3.0)]),
    (PlayedHat, &[("open", 0.05), ("with", 1.0), ("mic", 0.5), ("level", -0.5)]),
    (PlayedTom, &[("size", 13.5), ("decay", 1.2), ("muffle", 0.15), ("bottom", 0.8), ("mic", 0.5), ("drive", 0.3), ("level", -2.9)]),
    (PlayedHat, &[("open", 0.75), ("edge", 0.8), ("sizzle", 0.6), ("mic", 0.5), ("drive", 0.25), ("level", -2.5)]),
    (PlayedTom, &[("size", 12.0), ("decay", 1.1), ("muffle", 0.15), ("bottom", 0.8), ("mic", 0.5), ("drive", 0.3), ("level", -2.9)]),
    (PlayedTom, &[("size", 11.0), ("decay", 1.0), ("muffle", 0.15), ("bottom", 0.8), ("mic", 0.5), ("drive", 0.3), ("level", -3.1)]),
    (PlayedCymbal, &[("mic", 0.7), ("drive", 0.2), ("level", 0.5)]),
    (PlayedTom, &[("size", 10.0), ("decay", 0.9), ("muffle", 0.15), ("bottom", 0.8), ("mic", 0.5), ("drive", 0.3), ("level", -2.9)]),
    (PlayedCymbal, &[("size", 20.0), ("decay", 5.0), ("weight", 0.5), ("place", 0.45), ("tip", 0.5), ("bloom", 0.3), ("mic", 0.6), ("drive", 0.2)]),
];

const WALKING_BRUSHES: [Part; 16] = [
    (PlayedKick, JAZZ_KICK),
    (Stick, &[("hard", 0.35), ("mic", 0.4), ("level", 1.0)]),
    (PlayedSnare, BRUSH_TAP),
    (Stick, &[("kind", 6.0), ("hard", 0.3), ("mic", 0.5), ("level", 0.6)]),
    (PlayedSnare, BRUSH_SWEEP),
    (PlayedTom, &[("size", 14.0), ("tune", 1.0), ("decay", 1.4), ("muffle", 0.12), ("bottom", 0.8), ("tip", 0.25), ("mic", 0.45), ("level", -3.5)]),
    (PlayedHat, &[("open", 0.1), ("edge", 0.15), ("weight", 0.3), ("tone", 0.35), ("mic", 0.45), ("level", 4.1)]),
    (PlayedTom, &[("size", 13.5), ("tune", 1.5), ("decay", 1.3), ("muffle", 0.12), ("bottom", 0.8), ("tip", 0.25), ("mic", 0.45), ("level", -3.3)]),
    (PlayedHat, &[("open", 0.04), ("with", 1.0), ("weight", 0.3), ("tone", 0.35), ("mic", 0.45), ("level", -3.7)]),
    (PlayedTom, &[("size", 12.5), ("tune", 2.0), ("decay", 1.2), ("muffle", 0.12), ("bottom", 0.8), ("tip", 0.25), ("mic", 0.45), ("level", -3.5)]),
    (PlayedHat, &[("open", 0.7), ("edge", 0.4), ("weight", 0.3), ("tone", 0.35), ("mic", 0.45), ("level", -0.9)]),
    (PlayedTom, &[("size", 12.0), ("tune", 2.5), ("decay", 1.1), ("muffle", 0.12), ("bottom", 0.8), ("tip", 0.25), ("mic", 0.45), ("level", -3.5)]),
    (PlayedTom, &[("size", 11.0), ("tune", 3.0), ("decay", 1.0), ("muffle", 0.12), ("bottom", 0.8), ("tip", 0.25), ("mic", 0.45), ("level", -2.8)]),
    (PlayedCymbal, DARK_CRASH),
    (PlayedTom, &[("size", 10.0), ("tune", 3.0), ("decay", 0.9), ("muffle", 0.12), ("bottom", 0.8), ("tip", 0.25), ("mic", 0.45), ("level", -0.9)]),
    (PlayedCymbal, DARK_RIDE),
];

const TWO_TONE: [Part; 16] = [
    (PlayedKick, TWO_TONE_KICK),
    (Stick, &[("hard", 0.65), ("hollow", 0.4), ("level", 0.3)]),
    (PlayedSnare, TWO_TONE_SNARE),
    (Stick, &[("kind", 6.0), ("hard", 0.6), ("level", -4.2)]),
    (PlayedSnare, RIM_SHOT),
    (PlayedTom, &[("size", 16.0), ("tune", 2.0), ("decay", 0.7), ("muffle", 0.35), ("level", -2.0)]),
    (PlayedHat, &[("open", 0.16), ("edge", 0.4), ("weight", 0.6), ("tone", 0.6), ("level", -0.5)]),
    (PlayedTom, &[("size", 15.0), ("tune", 2.0), ("decay", 0.7), ("muffle", 0.35), ("level", -2.8)]),
    (PlayedHat, &[("open", 0.0), ("with", 1.0), ("weight", 0.6), ("tone", 0.6), ("level", -0.7)]),
    (PlayedTom, &[("size", 13.5), ("tune", 2.0), ("decay", 0.6), ("muffle", 0.35), ("level", -2.1)]),
    (PlayedHat, &[("open", 0.65), ("edge", 0.6), ("weight", 0.6), ("tone", 0.6), ("level", -3.8)]),
    (PlayedTom, &[("size", 12.0), ("tune", 2.0), ("decay", 0.6), ("muffle", 0.35), ("level", -2.0)]),
    (PlayedTom, &[("size", 11.0), ("tune", 2.0), ("decay", 0.5), ("muffle", 0.35), ("level", -1.4)]),
    (PlayedCymbal, BRIGHT_CRASH),
    (PlayedTom, &[("size", 10.0), ("tune", 2.0), ("decay", 0.5), ("muffle", 0.35), ("level", -1.1)]),
    (PlayedCymbal, &[("size", 20.0), ("decay", 5.0), ("weight", 0.8), ("place", 0.45), ("tip", 0.75), ("bloom", 0.1), ("tone", 0.65), ("level", -2.5)]),
];

/// The default kit.
pub fn kit() -> [(&'static str, Sound); 16] {
    named(&DRY_SEVENTIES)
}

fn named(parts: &[Part; 16]) -> [(&'static str, Sound); 16] {
    std::array::from_fn(|i| (PADS[i], make(parts[i].0, parts[i].1)))
}

/// Every kit, the default first. Made once.
pub fn kits() -> &'static [KitSounds] {
    static KITS: OnceLock<[KitSounds; 6]> = OnceLock::new();
    KITS.get_or_init(|| {
        let kit = |name, about, parts| KitSounds { name, about, sounds: named(parts) };
        [
            kit("Dry Seventies", "Taped heads, a pillow in the kick, close microphones: a warm, dead kit that fits nearly everything.", &DRY_SEVENTIES),
            kit("One Drop", "A deep round kick, a high tight snare, a hollow side stick and a timbale: the drums of slow Jamaican records.", &ONE_DROP),
            kit("Break Room", "An open twenty-inch kick and a ringing snare whose ghosts speak, heard from across a live room.", &BREAK_ROOM),
            kit("Walking Brushes", "Brushes tapped and drawn, a small open kick and a dark ride: a trio late at night.", &WALKING_BRUSHES),
            kit("Two-Tone", "Tight, quick and bright: a kit for playing fast off the beat.", &TWO_TONE),
            KitSounds { name: "Synthetic", about: "The drum machine this synth began as: tuned pulses, filtered noise, no wood anywhere.", sounds: factory::kit() },
        ]
    })
}
