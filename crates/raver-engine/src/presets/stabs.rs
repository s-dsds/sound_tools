//! Chord stabs. One key is the whole chord, as if it had been sampled off a record; the filter
//! closes behind it.

use super::phrases::{CHORDS, STAB};
use super::{new, Preset};
use crate::patch::Patch;

fn saws(name: &str, chord: &str) -> Patch {
    new(name)
        .chord(chord)
        .osc(1, "Saw", 0.7, 0)
        .osc(2, "Saw", 0.55, 0)
        .tuned(2, 0.0, 9.0)
        .osc(3, "Pulse", 0.35, 1)
        .unison(2, 7.0, 0.7)
        .filter("Ladder 24", 900.0, 0.18, 0.4, 3.2)
        .env(2, 0.5, 240.0, 0.1, 160.0)
        .env(1, 0.5, 420.0, 0.35, 140.0)
        .with("filter_vel", 0.25)
}

/// Sines at the pitches of an organ's drawbars.
fn organ(name: &str) -> Patch {
    new(name)
        .osc(1, "Sine", 0.8, 0)
        .osc(2, "Sine", 0.55, 1)
        .tuned(2, 7.0, 0.0)
        .osc(3, "Sine", 0.5, 1)
        .sub("Sine", 0.6, "-1 oct")
        .pick("filter", "Off")
}

pub fn all() -> Vec<Preset> {
    vec![
        saws("Minor Stab", "Minor").plays(STAB),
        saws("Major Stab", "Major").filter("Ladder 24", 1300.0, 0.15, 0.35, 3.0).plays(STAB),
        saws("Suspended Stab", "Sus 4").osc(3, "Saw", 0.4, 1).ensemble("Slow", 0.5, 0.45).plays(STAB),
        saws("Minor Seventh Stab", "Minor 7")
            .filter("Ladder 24", 520.0, 0.35, 0.3, 3.4)
            .env(2, 0.5, 170.0, 0.0, 120.0)
            .env(1, 0.5, 260.0, 0.0, 120.0)
            .plays(CHORDS),
        organ("Short Organ Stab")
            .chord("Minor")
            .env(1, 0.5, 170.0, 0.25, 60.0)
            .osc(3, "Triangle", 0.5, 2)
            .dist("Tube", 9.0, 0.1)
            .together()
            .route("Free env", "Osc 3 level", 0.5)
            .env(3, 0.5, 60.0, 0.0, 50.0)
            .plays(STAB),
        saws("Brassy Stab", "Major")
            .osc(3, "Saw", 0.45, 1)
            .path(-1.6, 45.0, 0.0, 40.0, 0.4)
            .filter("Ladder 24", 420.0, 0.12, 0.55, 4.2)
            .env(2, 26.0, 380.0, 0.35, 160.0)
            .env(1, 6.0, 420.0, 0.6, 120.0)
            .ensemble("Slow", 0.35, 0.35)
            .plays(STAB),
        saws("Warehouse Stab", "Fifths")
            .osc(1, "Pulse", 0.7, 0)
            .osc(2, "Pulse", 0.6, -1)
            .width(1, 0.35)
            .width(2, 0.42)
            .filter("Ladder 24", 700.0, 0.42, 0.6, 3.6)
            .dist("Tube", 14.0, -0.1)
            .together()
            .plays(STAB),
        saws("Hollow Stab", "Minor")
            .osc(1, "Pulse", 0.8, 0)
            .osc(2, "Pulse", 0.4, 1)
            .osc(3, "Triangle", 0.5, 0)
            .filter("Ladder 24", 1500.0, 0.25, 0.2, 1.8)
            .env(1, 0.5, 200.0, 0.0, 120.0)
            .plays(STAB),
        saws("Smoky Chord", "Minor 9")
            .osc(3, "Saw", 0.0, 0)
            .filter("Band 12", 750.0, 0.35, 0.35, 1.4)
            .env(2, 1.0, 420.0, 0.0, 300.0)
            .env(1, 2.0, 600.0, 0.0, 260.0)
            .ensemble("Slow", 0.6, 0.5)
            .plays(CHORDS),
        saws("Crushed Stab", "Minor")
            .osc(3, "Noise", 0.3, 0)
            .width(3, 0.5)
            .filter("Ladder 12", 1100.0, 0.3, 0.7, 3.0)
            .dist("Hard clip", 16.0, 0.1)
            .together()
            .env(1, 0.5, 210.0, 0.0, 70.0)
            .plays(STAB),
        saws("Swept Fifth Stab", "Fifth")
            .unison(5, 18.0, 0.9)
            .filter("Ladder 24", 300.0, 0.5, 0.45, 5.0)
            .env(2, 0.5, 520.0, 0.0, 300.0)
            .env(1, 0.5, 700.0, 0.2, 240.0)
            .plays(STAB),
    ]
}
