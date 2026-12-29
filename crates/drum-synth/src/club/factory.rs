//! The club sounds.

use crate::factory::{make, Settings};
use crate::Model::{self, *};
use crate::KitSounds;
use std::sync::OnceLock;

/// Grouped by model; the first of each is its default.
pub(crate) const SOUNDS: [(&str, Model, Settings); 22] = [
    ("Club kick", ClubKick, &[]),
    ("Half-time kick", ClubKick, HALF_TIME_KICK),
    ("Tight club kick", ClubKick, TIGHT_KICK),
    ("Long club kick", ClubKick, LONG_KICK),
    ("Club tom", ClubKick, TOM),
    ("Neuro snare", ClubSnare, &[]),
    ("Tight neuro snare", ClubSnare, TIGHT_SNARE),
    ("Half-time snare", ClubSnare, HALF_TIME_SNARE),
    ("Ghost club snare", ClubSnare, GHOST_SNARE),
    ("Hard snare", ClubSnare, HARD_SNARE),
    ("Club closed hat", ClubHat, &[]),
    ("Club tight hat", ClubHat, TIGHT_HAT),
    ("Club open hat", ClubHat, OPEN_HAT),
    ("Club shaker", ClubHat, SHAKER),
    ("Club ride", ClubRide, &[]),
    ("Club long ride", ClubRide, LONG_RIDE),
    ("Club crash", ClubRide, CRASH),
    ("Club splash", ClubRide, SPLASH),
    ("Club clap", ClubClap, &[]),
    ("Club wide clap", ClubClap, WIDE_CLAP),
    ("Club front clap", ClubClap, FRONT_CLAP),
    ("Club snap", ClubClap, SNAP),
];

pub(crate) const HALF_TIME_KICK: Settings = &[("decay", 480.0), ("hold", 60.0), ("length", 800.0), ("punch_time", 75.0)];
pub(crate) const TIGHT_KICK: Settings = &[("decay", 240.0), ("hold", 25.0), ("length", 260.0), ("punch_time", 36.0), ("click", 1.2)];
pub(crate) const LONG_KICK: Settings = &[("decay", 1000.0), ("hold", 90.0), ("length", 1200.0), ("body", 0.0), ("finish", 4.0)];
pub(crate) const TOM: Settings =
    &[("tune", 17.0), ("decay", 420.0), ("punch", 9.0), ("punch_time", 90.0), ("knock", 7.0), ("click", 0.6), ("body", 0.0), ("finish", 5.0)];
pub(crate) const TIGHT_SNARE: Settings =
    &[("tune", 2.5), ("body_decay", 40.0), ("noise_hold", 22.0), ("noise_decay", 34.0), ("tail", -20.0), ("tail_decay", 60.0)];
pub(crate) const HALF_TIME_SNARE: Settings =
    &[("tune", -1.4), ("body_decay", 75.0), ("noise_hold", 90.0), ("noise_decay", 110.0), ("tail", -10.0), ("tail_decay", 160.0)];
pub(crate) const GHOST_SNARE: Settings =
    &[("body", -9.0), ("body_decay", 22.0), ("noise_hold", 18.0), ("noise_decay", 20.0), ("tail", -24.0), ("tail_decay", 36.0), ("crack", 0.6)];
pub(crate) const HARD_SNARE: Settings = &[("finish", 10.0), ("noise_hold", 55.0)];
pub(crate) const TIGHT_HAT: Settings = &[("decay", 9.0), ("hold", 2.0), ("low_cut", 7500.0)];
pub(crate) const OPEN_HAT: Settings = &[("decay", 110.0), ("hold", 12.0)];
pub(crate) const SHAKER: Settings =
    &[("metal", 0.0), ("soften", 3.0), ("hold", 2.0), ("decay", 14.0), ("low_cut", 5000.0), ("second", 22.0)];
pub(crate) const LONG_RIDE: Settings = &[("decay", 420.0), ("air", 0.6), ("ping", 0.25)];
pub(crate) const CRASH: Settings = &[("decay", 840.0), ("soften", 3.0), ("metal", 0.3), ("ping", 0.0), ("air", 0.9), ("low_cut", 3000.0), ("width", 0.6)];
pub(crate) const SPLASH: Settings = &[("tune", 4.0), ("decay", 260.0), ("soften", 1.5), ("metal", 0.35), ("ping", 0.0), ("air", 0.8), ("low_cut", 3500.0), ("width", 0.6)];
pub(crate) const WIDE_CLAP: Settings = &[("width", 0.75), ("decay", 110.0), ("spread", 12.0)];
pub(crate) const FRONT_CLAP: Settings = &[("width", 0.25), ("finish", 7.0), ("low_cut", 1100.0), ("tone", 0.6)];
pub(crate) const SNAP: Settings = &[("hands", 2.0), ("spread", 6.0), ("decay", 22.0), ("low_cut", 1800.0), ("tone", 0.65)];

/// A pad: its name, its model and what it changes of the model's defaults.
type Part = (&'static str, Model, Settings);

/// Two steps and what neurofunk needs around them.
const MODERN_BASS: [Part; 16] = [
    ("Kick", ClubKick, &[]),
    ("Ghost snare", ClubSnare, GHOST_SNARE),
    ("Snare", ClubSnare, &[]),
    ("Clap", ClubClap, &[]),
    ("Half-time snare", ClubSnare, HALF_TIME_SNARE),
    ("Half-time kick", ClubKick, HALF_TIME_KICK),
    ("Closed hat", ClubHat, &[]),
    ("Tight snare", ClubSnare, TIGHT_SNARE),
    ("Shaker", ClubHat, SHAKER),
    ("Low tom", ClubKick, &[("tune", 12.0), ("decay", 460.0), ("punch", 9.0), ("punch_time", 90.0), ("knock", 7.0), ("click", 0.6), ("body", 0.0), ("finish", 5.0)]),
    ("Open hat", ClubHat, OPEN_HAT),
    ("High tom", ClubKick, &[("tune", 19.0), ("decay", 380.0), ("punch", 9.0), ("punch_time", 80.0), ("knock", 7.0), ("click", 0.6), ("body", 0.0), ("finish", 5.0)]),
    ("Tight closed hat", ClubHat, TIGHT_HAT),
    ("Crash", ClubRide, CRASH),
    ("Splash", ClubRide, SPLASH),
    ("Ride", ClubRide, &[]),
];

/// The same drums where there is room between them: longer, wider, heavier.
const HALF_TIME: [Part; 16] = [
    ("Kick", ClubKick, HALF_TIME_KICK),
    ("Ghost snare", ClubSnare, GHOST_SNARE),
    ("Snare", ClubSnare, HALF_TIME_SNARE),
    ("Clap", ClubClap, WIDE_CLAP),
    ("Tight snare", ClubSnare, &[("tune", -0.7), ("noise_hold", 30.0), ("noise_decay", 45.0), ("finish", 6.0)]),
    ("Long kick", ClubKick, LONG_KICK),
    ("Closed hat", ClubHat, &[("decay", 24.0)]),
    ("Tight kick", ClubKick, TIGHT_KICK),
    ("Shaker", ClubHat, SHAKER),
    ("Low tom", ClubKick, &[("tune", 9.0), ("decay", 600.0), ("punch", 9.0), ("punch_time", 100.0), ("knock", 7.0), ("click", 0.6), ("body", 0.0), ("finish", 5.0)]),
    ("Open hat", ClubHat, &[("decay", 150.0), ("hold", 16.0)]),
    ("High tom", ClubKick, &[("tune", 16.0), ("decay", 480.0), ("punch", 9.0), ("punch_time", 90.0), ("knock", 7.0), ("click", 0.6), ("body", 0.0), ("finish", 5.0)]),
    ("Snap", ClubClap, SNAP),
    ("Crash", ClubRide, &[("decay", 1000.0), ("soften", 4.0), ("metal", 0.3), ("ping", 0.0), ("air", 0.9), ("low_cut", 3000.0), ("width", 0.6)]),
    ("Splash", ClubRide, SPLASH),
    ("Ride", ClubRide, LONG_RIDE),
];

/// Around a hard kick from elsewhere, or with a clean one of its own.
const HARD_DANCE: [Part; 16] = [
    ("Kick", ClubKick, TIGHT_KICK),
    ("Ghost snare", ClubSnare, GHOST_SNARE),
    ("Snare", ClubSnare, HARD_SNARE),
    ("Clap", ClubClap, FRONT_CLAP),
    ("Roll snare", ClubSnare, &[("tune", 1.5), ("body_decay", 32.0), ("noise_hold", 16.0), ("noise_decay", 26.0), ("tail", -30.0), ("finish", 9.0)]),
    ("Long kick", ClubKick, &[]),
    ("Closed hat", ClubHat, &[("finish", 5.0)]),
    ("Wide clap", ClubClap, WIDE_CLAP),
    ("Shaker", ClubHat, SHAKER),
    ("Low tom", ClubKick, &[("tune", 12.0), ("decay", 360.0), ("punch", 9.0), ("punch_time", 70.0), ("knock", 7.0), ("click", 0.8), ("body", 0.0), ("finish", 8.0)]),
    ("Open hat", ClubHat, &[("decay", 75.0), ("hold", 25.0), ("finish", 6.0)]),
    ("High tom", ClubKick, &[("tune", 19.0), ("decay", 300.0), ("punch", 9.0), ("punch_time", 60.0), ("knock", 7.0), ("click", 0.8), ("body", 0.0), ("finish", 8.0)]),
    ("Snap", ClubClap, SNAP),
    ("Crash", ClubRide, CRASH),
    ("Splash", ClubRide, SPLASH),
    ("Ride", ClubRide, LONG_RIDE),
];

/// The club kits, in the order they came. Made once.
pub(crate) fn kits() -> &'static [KitSounds] {
    static KITS: OnceLock<[KitSounds; 3]> = OnceLock::new();
    KITS.get_or_init(|| {
        let kit = |name, about, parts: &[Part; 16]| KitSounds { name, about, sounds: parts.map(|(name, model, s)| (name, make(model, s))) };
        [
            kit("Modern Bass", "Clean and dense, no room: a kick that leaves in time for the bass and a snare at 195 Hz. Drum and bass, neurofunk.", &MODERN_BASS),
            kit("Half-Time", "The same drums with room between them: a longer kick, a wide heavy snare at 180 Hz. Dubstep and slower.", &HALF_TIME),
            kit("Hard Dance", "A clean short kick, a clap in front, a dense snare for rolls and a long ride: around a hard kick or with its own.", &HARD_DANCE),
        ]
    })
}
