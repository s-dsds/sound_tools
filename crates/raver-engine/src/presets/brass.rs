//! Horn sections and strings, for ska, funk and soft moments. The mouth opens after the note has
//! begun and the players come up to the pitch from below.

use super::phrases::{HITS, PAD, SKA, SOLO};
use super::{new, Preset};
use crate::patch::Patch;

fn horns(name: &str) -> Patch {
    new(name)
        .osc(1, "Saw", 0.8, 0)
        .osc(2, "Saw", 0.6, 0)
        .tuned(2, 0.0, 6.0)
        .unison(2, 6.0, 0.6)
        .path(-1.8, 55.0, 0.0, 40.0, 0.4)
        .filter("Ladder 24", 650.0, 0.1, 0.35, 2.6)
        .env(2, 34.0, 420.0, 0.55, 120.0)
        .env(1, 9.0, 400.0, 0.85, 90.0)
        .set(&[("drift", 0.35), ("filter_key", 0.6), ("filter_vel", 0.35)])
}

fn strings(name: &str) -> Patch {
    new(name)
        .osc(1, "Saw", 0.7, 0)
        .osc(2, "Saw", 0.6, 0)
        .tuned(2, 0.0, -8.0)
        .osc(3, "Saw", 0.35, 1)
        .unison(3, 9.0, 0.9)
        .filter("Ladder 12", 2600.0, 0.05, 0.05, 0.0)
        .env(1, 260.0, 300.0, 1.0, 620.0)
        .lfo(1, "Sine", 5.1)
        .set(&[("lfo1_fade", 700.0), ("drift", 0.4), ("filter_key", 0.4)])
        .bends("LFO 1", "Pitch", 0.07)
        .ensemble("Ensemble", 0.5, 0.6)
}

pub fn all() -> Vec<Preset> {
    vec![
        horns("Horn Section Stab").ensemble("Slow", 0.3, 0.3).plays(HITS),
        horns("Offbeat Horns")
            .osc(3, "Pulse", 0.4, 0)
            .width(3, 0.22)
            .path(-1.0, 40.0, 0.0, 40.0, 0.4)
            .filter("Ladder 24", 900.0, 0.12, 0.4, 2.3)
            .env(2, 18.0, 260.0, 0.5, 80.0)
            .plays(SKA),
        horns("Funk Punch Horns")
            .osc(3, "Saw", 0.5, 1)
            .path(-3.0, 65.0, 0.4, 50.0, 0.4)
            .fall(-5.0, 180.0)
            .env(2, 22.0, 240.0, 0.45, 100.0)
            .env(1, 5.0, 300.0, 0.8, 130.0)
            .dist("Tube", 7.0, 0.1)
            .plays(HITS),
        horns("Solo Horn")
            .unison(1, 0.0, 0.0)
            .osc(2, "Pulse", 0.45, 0)
            .width(2, 0.18)
            .mono("Legato", 55.0)
            .with("glide_tied", 1.0)
            .lfo(1, "Sine", 5.3)
            .set(&[("lfo1_fade", 600.0)])
            .bends("LFO 1", "Pitch", 0.22)
            .route("LFO 1", "Cutoff", 0.03)
            .plays(SOLO),
        horns("Low Trombones")
            .osc(3, "Pulse", 0.4, -1)
            .width(3, 0.3)
            .path(-2.5, 90.0, 0.0, 40.0, 0.3)
            .filter("Ladder 24", 420.0, 0.1, 0.45, 2.6)
            .env(2, 55.0, 600.0, 0.5, 140.0)
            .plays(SKA),
        horns("Soft Brass Pad")
            .unison(4, 9.0, 0.8)
            .path(-0.5, 160.0, 0.0, 60.0, 0.3)
            .filter("Ladder 24", 520.0, 0.08, 0.15, 1.9)
            .env(2, 420.0, 2200.0, 0.6, 700.0)
            .env(1, 170.0, 300.0, 1.0, 700.0)
            .ensemble("Slow", 0.45, 0.4)
            .plays(PAD),
        strings("Soft Strings").plays(PAD),
        strings("String Machine").osc(3, "Saw", 0.7, 1).filter("High 12", 260.0, 0.0, 0.0, 0.0).env(1, 90.0, 300.0, 1.0, 900.0).ensemble("Ensemble", 0.7, 0.75).plays(PAD),
        strings("Disco Strings")
            .osc(3, "Saw", 0.8, 1)
            .path(-2.0, 90.0, 0.0, 40.0, 0.4)
            .filter("Ladder 12", 4800.0, 0.05, 0.1, 0.0)
            .env(1, 45.0, 300.0, 1.0, 320.0)
            .plays(SKA),
        strings("Short Bows")
            .env(1, 22.0, 260.0, 0.3, 160.0)
            .filter("Ladder 12", 1500.0, 0.1, 0.15, 1.6)
            .env(2, 15.0, 220.0, 0.2, 140.0)
            .ensemble("Slow", 0.4, 0.35)
            .plays(HITS),
    ]
}
