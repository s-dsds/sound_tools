//! Leads, chords and screeches for loud modern music: wide, smooth at the top, and out of the way
//! of the kick. Whatever is bent here is bent clean.

use super::phrases::{ACID, ANTHEM, CHANTS, HALO, OFFBEAT, PLUCK, RUNS, SCREECH, SIREN, TUNE};
use super::{new, Preset};
use crate::patch::Patch;

/// Saws with an octave over them.
fn saws(name: &str, copies: usize, detune: f32) -> Patch {
    wide(name).osc(1, "Saw", 0.4, 0).osc(2, "Saw", 0.25, 1).unison(copies, detune, 1.0).filter("Low 12", 15_000.0, 0.0, 0.0, 0.0)
}

fn wide(name: &str) -> Patch {
    new(name).pick("dist_quality", "Clean").with("drift", 0.1).lfo(2, "Sine", 5.6).wheel_vibrato(2)
}

/// A square and a saw, short, with the pitch arriving from just under the note.
fn frenchcore(name: &str, decay: f32) -> Patch {
    wide(name)
        .osc(1, "Saw", 0.35, 0)
        .osc(2, "Pulse", 0.3, 0)
        .unison(5, 17.0, 1.0)
        .path(-1.0, 20.0, 0.0, 1.0, 0.3)
        .filter("Low 12", 15_000.0, 0.0, 0.0, 0.0)
        .dist("Tube", 17.0, 0.0)
        .with("dist_mix", 0.7)
        .together()
        .env(1, 0.5, decay, 0.0, 40.0)
}

pub fn all() -> Vec<Preset> {
    vec![
        saws("Anthem Lead", 9, 26.0)
            .dist("Tube", 14.0, 0.0)
            .with("dist_mix", 0.35)
            .together()
            .finish(220.0, 0.5)
            .env(1, 1.0, 500.0, 0.85, 180.0)
            .plays(ANTHEM),
        saws("Anthem Lead Dry", 9, 26.0).finish(220.0, 0.5).env(1, 1.0, 500.0, 0.85, 180.0).plays(ANTHEM),
        wide("Hard Screech")
            .osc(1, "Saw", 0.05, 0)
            .osc(2, "Saw", 0.2, 0)
            .with("sync", 1.0)
            .unison(3, 9.0, 0.65)
            .mono("Legato", 45.0)
            .bends("Free env", "Osc 2 pitch", 19.0)
            .env(3, 120.0, 300.0, 1.0, 200.0)
            .filter("Band 12", 1800.0, 0.6, 0.0, 0.0)
            .dist("Hard clip", 34.0, -0.1)
            .finish(350.0, 0.0)
            .env(1, 1.0, 300.0, 1.0, 70.0)
            .plays(SCREECH),
        wide("Raw Screech")
            .osc(1, "Pulse", 0.1, 0)
            .osc(2, "Sine", 0.0, 0)
            .with("fm", 0.34)
            .route("Key", "Bend 1 by 2", -0.4)
            .unison(3, 7.0, 0.6)
            .mono("Legato", 45.0)
            .synced(1, "Triangle", "1/16", "Song")
            .route("LFO 1", "Cutoff", 0.16)
            .filter("Low 12", 2400.0, 0.55, 0.0, 0.0)
            .dist("Hard clip", 44.0, -0.25)
            .finish(350.0, 0.0)
            .env(1, 1.0, 300.0, 1.0, 70.0)
            .plays(SCREECH),
        frenchcore("Frenchcore Lead", 160.0).finish(220.0, 0.6).plays(TUNE),
        frenchcore("Frenchcore Pluck", 90.0).finish(220.0, 0.6).plays(RUNS),
        wide("Acid Clean")
            .osc(1, "Saw", 0.1, 0)
            .mono("Legato", 55.0)
            .with("glide_tied", 1.0)
            .filter("Ladder 24", 620.0, 0.7, 0.0, 3.5)
            .env(2, 0.5, 190.0, 0.0, 150.0)
            .with("filter_vel", 0.3)
            .dist("Tube", 32.0, 0.0)
            .env(1, 0.5, 600.0, 0.6, 30.0)
            .plays(ACID),
        saws("Euphoric Chord", 9, 30.0).finish(180.0, 0.5).env(1, 2.0, 700.0, 0.8, 260.0).plays(CHANTS),
        saws("Euphoric Pad", 9, 24.0)
            .filter("Low 12", 3800.0, 0.0, 0.0, 0.0)
            .finish(180.0, 0.8)
            .env(1, 300.0, 300.0, 1.0, 900.0)
            .plays(HALO),
        saws("Festival Pluck", 7, 18.0)
            .osc(1, "Saw", 0.2, 0)
            .osc(2, "Saw", 0.14, 1)
            .filter("Ladder 24", 900.0, 0.1, 0.0, 5.0)
            .env(2, 0.5, 160.0, 0.0, 160.0)
            .dist("Tube", 16.0, 0.0)
            .with("dist_mix", 0.5)
            .together()
            .finish(180.0, 0.6)
            .env(1, 0.5, 420.0, 0.0, 200.0)
            .plays(PLUCK),
        saws("Fifth Stab", 5, 16.0)
            .with("spread", 0.9)
            .chord("Fifths")
            .dist("Hard clip", 18.0, 0.0)
            .together()
            .finish(180.0, 0.1)
            .env(1, 0.5, 120.0, 0.0, 60.0)
            .plays(CHANTS),
        wide("Offbeat Saw Bass")
            .osc(1, "Saw", 0.35, 0)
            .sub("Sine", 0.3, "Same")
            .mono("Mono", 0.0)
            .filter("Ladder 24", 2200.0, 0.1, 0.0, 2.2)
            .dist("Tube", 17.0, 0.0)
            .env(2, 0.5, 90.0, 0.0, 60.0)
            .with("filter_key", 0.0)
            .env(1, 0.5, 110.0, 0.0, 30.0)
            .plays(OFFBEAT),
        wide("Siren Clean")
            .osc(1, "Sine", 0.6, 0)
            .osc(2, "Triangle", 0.6, 0)
            .unison(3, 8.0, 0.7)
            .synced(1, "Sine", "1/2", "Note")
            .bends("LFO 1", "Pitch", 6.0)
            .with("tune", 6.0)
            .mono("Legato", 40.0)
            .pick("filter", "Off")
            .finish(180.0, 0.0)
            .env(1, 8.0, 300.0, 1.0, 220.0)
            .plays(SIREN),
        wide("Hoover Clean")
            .osc(1, "Cut saw", 0.8, 0)
            .osc(2, "Cut saw", 0.6, 1)
            .width(1, 0.6)
            .width(2, 0.55)
            .lfo(1, "Triangle", 4.3)
            .route("LFO 1", "Osc 1 width", 0.25)
            .route("LFO 1", "Osc 2 width", -0.25)
            .unison(5, 17.0, 0.9)
            .path(7.0, 60.0, 0.0, 60.0, 0.4)
            .filter("Low 12", 14_000.0, 0.0, 0.0, 0.0)
            .dist("Hard clip", 9.0, 0.0)
            .together()
            .finish(200.0, 0.3)
            .env(1, 1.0, 300.0, 1.0, 180.0)
            .plays(TUNE),
    ]
}
